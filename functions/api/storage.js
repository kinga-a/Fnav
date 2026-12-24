// 统一存储接口 v2.3 - 性能优化版
// 支持 EdgeOne Pages / Cloudflare Workers

import { getKV, getCorsHeaders, verifyAuth, jsonResponse, getAuthToken, timingSafeEqual } from './_kvAdapter.js';

const STORAGE_KEYS = {
  CONFIG_KEY: 'config',
  CATEGORIES_CONFIG_KEY: 'cate_config',
};

const CONFIG_SECTIONS = ['ai', 'website', 'mastodon', 'weather', 'search', 'icon', 'view', 'ui'];

// 敏感 key：即使鉴权逻辑将来再次失效，也必须在任何读取路径中显式拒绝
const DENIED_KEYS = ['auth_token', 'last_token', 'totp_secret', 'totp_recovery', 'totp_pending'];

// 允许通过 ?key= 直接读取的 KV key 前缀白名单
const ALLOWED_KEY_PREFIXES = ['config', 'cate_config', 'links:', 'favicon:'];

// 敏感配置段：getConfig 单值/批量读取时必须鉴权；即使匿名批量被放行也绝不返回（纵深防御）
const SENSITIVE_SECTIONS = new Set(['ai']);

function isDeniedKey(key) {
  return DENIED_KEYS.some(k => key === k || key.startsWith(`${k}:`));
}

function isAllowedKey(key) {
  return ALLOWED_KEY_PREFIXES.some(p => key.startsWith(p));
}

const CATEGORY_TOKEN_TTL_MS = 2 * 60 * 60 * 1000;
const CATEGORY_HASH_PREFIX = 'pbkdf2-sha256$';
const CATEGORY_PBKDF2_ITERATIONS = 120000;

function bytesToBase64Url(bytes) {
  let binary = '';
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunkSize));
  }
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

function base64UrlToBytes(value) {
  const padded = value.replace(/-/g, '+').replace(/_/g, '/').padEnd(Math.ceil(value.length / 4) * 4, '=');
  const binary = atob(padded);
  return Uint8Array.from(binary, (char) => char.charCodeAt(0));
}

async function deriveCategoryPasswordBits(password, salt, iterations) {
  const passwordBytes = new TextEncoder().encode(password);

  // EdgeOne 云函数为 Node 运行时；优先使用内置 crypto，避免外部依赖未随函数包发布。
  try {
    const runtimeImport = new Function('specifier', 'return import(specifier)');
    const nodeCrypto = await runtimeImport('node:crypto');
    return new Uint8Array(nodeCrypto.pbkdf2Sync(passwordBytes, salt, iterations, 32, 'sha256'));
  } catch (nodeError) {
    try {
      const keyMaterial = await crypto.subtle.importKey(
        'raw',
        passwordBytes,
        { name: 'PBKDF2' },
        false,
        ['deriveBits'],
      );
      const bits = await crypto.subtle.deriveBits(
        {
          name: 'PBKDF2',
          salt,
          iterations,
          hash: { name: 'SHA-256' },
        },
        keyMaterial,
        256,
      );
      return new Uint8Array(bits);
    } catch (webCryptoError) {
      console.error('category-pbkdf2-derive-failed', nodeError, webCryptoError);
      throw webCryptoError;
    }
  }
}

async function hashCategoryPassword(password) {
  const salt = crypto.getRandomValues(new Uint8Array(16));
  const bits = await deriveCategoryPasswordBits(password, salt, CATEGORY_PBKDF2_ITERATIONS);
  return `${CATEGORY_HASH_PREFIX}${CATEGORY_PBKDF2_ITERATIONS}$${bytesToBase64Url(salt)}$${bytesToBase64Url(bits)}`;
}

function isHashedCategoryPassword(value) {
  return typeof value === 'string' && value.startsWith(CATEGORY_HASH_PREFIX);
}

async function verifyCategoryPassword(input, stored) {
  if (typeof input !== 'string' || typeof stored !== 'string' || !stored) return false;

  if (!isHashedCategoryPassword(stored)) {
    return timingSafeEqual(input.trim(), stored.trim());
  }

  try {
    const [, iterationsText, saltText, expectedHash] = stored.split('$');
    const iterations = Number(iterationsText);
    if (!Number.isInteger(iterations) || iterations < 10000 || !saltText || !expectedHash) {
      return false;
    }
    const saltBytes = base64UrlToBytes(saltText);
    const bits = await deriveCategoryPasswordBits(input.trim(), saltBytes, iterations);
    return timingSafeEqual(bytesToBase64Url(bits), expectedHash);
  } catch {
    return false;
  }
}

async function mergeCategoriesForSave(kv, incomingCategories) {
  if (!Array.isArray(incomingCategories)) {
    throw new TypeError('categories must be an array');
  }

  const existingData = await kv.get(STORAGE_KEYS.CATEGORIES_CONFIG_KEY);
  const existingCategories = existingData ? JSON.parse(existingData) : [];
  const existingPasswords = new Map(existingCategories.map((cat) => [cat.id, cat.password]));

  return Promise.all(incomingCategories.map(async (cat) => {
    const { clearPassword, hasPassword, ...rest } = cat || {};
    let password;

    if (clearPassword) {
      password = undefined;
    } else if (typeof rest.password === 'string' && rest.password.trim()) {
      password = await hashCategoryPassword(rest.password.trim());
    } else {
      const existingPassword = existingPasswords.get(cat?.id);
      if (typeof existingPassword === 'string' && existingPassword.trim()) {
        if (isHashedCategoryPassword(existingPassword)) {
          password = existingPassword;
        } else {
          try {
            password = await hashCategoryPassword(existingPassword.trim());
          } catch (error) {
            // 密码哈希运行时异常不应阻断分类元数据保存；保留已有凭据，解锁逻辑仍兼容明文。
            console.error('category-password-upgrade-failed', cat?.id, error);
            password = existingPassword;
          }
        }
      } else {
        password = undefined;
      }
    }

    return { ...rest, password };
  }));
}

async function categoryTokenSecret(env) {
  return env.CATEGORY_UNLOCK_SECRET || env.PASSWORD || '';
}

async function signCategoryToken(env, categoryId, expiresAt) {
  const secret = await categoryTokenSecret(env);
  if (!secret) return null;
  const key = await crypto.subtle.importKey(
    'raw',
    new TextEncoder().encode(secret),
    { name: 'HMAC', hash: 'SHA-256' },
    false,
    ['sign'],
  );
  const signature = await crypto.subtle.sign('HMAC', key, new TextEncoder().encode(`${categoryId}.${expiresAt}`));
  const encoded = btoa(String.fromCharCode(...new Uint8Array(signature)))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
  return `${encoded}.${expiresAt}`;
}

async function verifyCategoryToken(env, categoryId, token) {
  if (typeof token !== 'string') return false;
  const separator = token.lastIndexOf('.');
  if (separator <= 0) return false;
  const expiresAt = Number(token.slice(separator + 1));
  if (!Number.isFinite(expiresAt) || expiresAt < Date.now()) return false;
  const expected = await signCategoryToken(env, categoryId, expiresAt);
  return expected !== null && timingSafeEqual(expected, token);
}

async function readVerifiedCategoryTokens(env, request, url) {
  const unlockedCategories = new Set();
  const tokensParam = request.headers.get('x-category-tokens')
    || url.searchParams.get('categoryTokens');
  if (!tokensParam) return unlockedCategories;

  try {
    const tokens = JSON.parse(tokensParam);
    if (!tokens || typeof tokens !== 'object' || Array.isArray(tokens)) {
      return unlockedCategories;
    }
    for (const [categoryId, token] of Object.entries(tokens)) {
      if (typeof categoryId === 'string' && await verifyCategoryToken(env, categoryId, token)) {
        unlockedCategories.add(categoryId);
      }
    }
  } catch {
    // 非法 token 集合按“未解锁”处理，不能影响公开数据读取。
  }
  return unlockedCategories;
}

/**
 * 判断某 getConfig 请求是否需要鉴权
 *  - true / favicon / categories / links 为访客浏览所需，匿名放行
 *  - 批量请求只要包含任一敏感 section 就必须鉴权
 *  - 单值请求命中敏感 section 就必须鉴权
 */
function requiresAuthForConfig(getConfig) {
  if (!getConfig) return false;
  if (getConfig === 'true') return false;
  if (getConfig === 'favicon' || getConfig === 'categories' || getConfig === 'links') return false;
  if (getConfig.includes(',')) {
    // 批量：只要含敏感 section 就要求鉴权
    return getConfig.split(',').some(s => SENSITIVE_SECTIONS.has(s.trim()));
  }
  return SENSITIVE_SECTIONS.has(getConfig);
}

async function readConfigSection(kv, section) {
  const sectionStr = await kv.get(`config:${section}`);
  if (sectionStr) return JSON.parse(sectionStr);
  const configStr = await kv.get('config');
  const config = configStr ? JSON.parse(configStr) : {};
  return config[section] || null;
}

async function mergeAllConfigSections(kv) {
  const merged = {};
  let hasAnyIndividual = false;
  const results = await Promise.all(CONFIG_SECTIONS.map(async (s) => {
    const v = await kv.get(`config:${s}`);
    if (v) { hasAnyIndividual = true; return [s, JSON.parse(v)]; }
    return null;
  }));
  for (const r of results) {
    if (r) merged[r[0]] = r[1];
  }
  if (hasAnyIndividual) {
    const configStr = await kv.get('config');
    if (configStr) {
      const legacy = JSON.parse(configStr);
      for (const s of CONFIG_SECTIONS) {
        if (!merged[s] && legacy[s]) merged[s] = legacy[s];
      }
    }
    return merged;
  }
  const configStr = await kv.get('config');
  return configStr ? JSON.parse(configStr) : {};
}

function categoryLinksKey(categoryId) {
  return `links:${categoryId}`;
}

class StorageWriteError extends Error {
  constructor(stage, cause) {
    super(cause instanceof Error ? cause.message : String(cause));
    this.name = 'StorageWriteError';
    this.stage = stage;
    this.cause = cause;
  }
}

// 读取所有分类链接（带密码过滤 + 私人书签过滤）
async function readAllCategoryLinks(kv, categories, unlockedCategories = new Set(), isAdmin = false) {
  if (categories.length === 0) return [];

  const linkPromises = categories.map(async (cat) => {
    const hasPassword = cat.password && cat.password.trim() !== '';
    const isUnlocked = unlockedCategories.has(cat.id);

    if (hasPassword && !isUnlocked && !isAdmin) {
      return [];
    }

    const data = await kv.get(categoryLinksKey(cat.id));
    const links = data ? JSON.parse(data) : [];
    // 私人书签（isPrivate）：未登录（非管理员）时剔除，与前端可见性一致
    return isAdmin ? links : links.filter(l => !l.isPrivate);
  });

  const linkArrays = await Promise.all(linkPromises);
  return linkArrays.flat();
}

// 保存链接到对应的分类 key。
// EdgeOne KV 对短时间并发写/删并不保证稳定，顺序执行并保留明确阶段，便于定位。
async function saveCategoryLinks(kv, links, categories) {
  if (!Array.isArray(links)) {
    throw new StorageWriteError('links-validate', new Error('links must be an array'));
  }

  const grouped = {};
  for (const link of links) {
    const rawCatId = link && (link.categoryId || link.category_id);
    const catId = typeof rawCatId === 'string' && rawCatId.trim() ? rawCatId : 'common';
    if (!grouped[catId]) grouped[catId] = [];
    grouped[catId].push(link);
  }

  for (const [catId, catLinks] of Object.entries(grouped)) {
    const key = categoryLinksKey(catId);
    if (key.length > 512) {
      throw new StorageWriteError(`links-key-too-long:${catId.slice(0, 32)}`);
    }
    let value;
    try {
      value = JSON.stringify(catLinks);
    } catch (cause) {
      throw new StorageWriteError(`links-stringify:${catId}`, cause);
    }
    try {
      await kv.put(key, value);
    } catch (cause) {
      throw new StorageWriteError(`links-put:${catId}`, cause);
    }
  }

  // [修复] 删空的分类：用空数组覆盖旧值，避免旧书签刷新复活。
  // EdgeOne KV 对不存在的 key 执行 delete 可能返回 system_error_111；
  // 幂等 put('[]') 同时兼容“key 不存在”和“key 中仍有旧数据”两种状态。
  for (const cat of categories || []) {
    const catId = cat && cat.id;
    if (!catId || grouped[catId]) continue;
    try {
      await kv.put(categoryLinksKey(catId), '[]');
    } catch (cause) {
      throw new StorageWriteError(`links-clear-empty:${catId}`, cause);
    }
  }
}

export async function onRequest(context) {
  const { request, env } = context;
  const corsHeaders = getCorsHeaders(env, request);
  const url = new URL(request.url);

  if (request.method === 'OPTIONS') {
    return new Response(null, { status: 204, headers: corsHeaders });
  }

  let requestStage = 'init';
  let authenticatedForError = false;

  try {
    requestStage = 'kv-init';
    const kv = getKV(env);

    if (request.method === 'GET') {
      requestStage = 'get-dispatch';
      const checkAuth = url.searchParams.get('checkAuth');
      const getConfig = url.searchParams.get('getConfig');
      const key = url.searchParams.get('key');
      const readOnly = url.searchParams.get('readOnly');
      const category = url.searchParams.get('category');
      const categoryPassword = request.headers.get('x-category-password')
        || url.searchParams.get('catPassword');

      if (checkAuth === 'true') {
        // 增强：若请求携带 Token，顺带验证其有效性（被其他设备登录踢下线时前端可自动登出）
        const providedToken = getAuthToken(request);
        let tokenValid = null;
        if (providedToken) {
          tokenValid = await verifyAuth({
            providedPassword: providedToken,
            serverPassword: env.PASSWORD,
            kv,
          });
        }
        // 是否已开启 TOTP 两步验证（登录弹窗据此显示动态码输入框）
        const totpEnabled = !!(await kv.get('totp_secret'));
        return jsonResponse({
          hasPassword: !!env.PASSWORD,
          requiresAuth: !!env.PASSWORD,
          readOnlyAccess: true,
          capabilities: { upload: true },
          tokenValid,
          totpEnabled,
        }, 200, corsHeaders);
      }

      // [安全] VULN-01（补漏）：getConfig 读取敏感配置段（如 ai）需鉴权。
      // 单值 ai → 未鉴权 401（防直接偷 Key）；
      // 批量含 ai → 未鉴权时剔除 ai 段返回其余（200），不破坏前端匿名加载；已鉴权返回全部。
      const configIsAdmin = await verifyAuth({
        providedPassword: getAuthToken(request),
        serverPassword: env.PASSWORD,
        kv,
      });
      if (getConfig && !getConfig.includes(',') && requiresAuthForConfig(getConfig) && !configIsAdmin) {
        return jsonResponse({ error: '需要密码验证' }, 401, corsHeaders);
      }

      // 优化：支持批量获取多个配置 ?getConfig=search,website,ai
      if (getConfig && getConfig.includes(',')) {
        const requestedSections = getConfig.split(',').filter(s => CONFIG_SECTIONS.includes(s) || s === 'true');
        const configMap = {};

        if (requestedSections.includes('true') || requestedSections.length === 0) {
          // 获取全部配置 + 链接 + 分类
          const categoriesData = await kv.get(STORAGE_KEYS.CATEGORIES_CONFIG_KEY);
          const allCategories = categoriesData ? JSON.parse(categoriesData) : [];

          // 分类解锁状态只能来自服务端签名 Token，不能信任客户端传入的分类 ID 列表。
          const unlockedCategories = configIsAdmin
            ? new Set()
            : await readVerifiedCategoryTokens(env, request, url);

          const links = await readAllCategoryLinks(kv, allCategories, unlockedCategories, configIsAdmin);
          const sanitizedCategories = allCategories.map(({ password, ...rest }) => ({
            ...rest,
            hasPassword: !!(password && password.trim() !== '')
          }));

          // 同时获取所有配置
          const allConfig = await mergeAllConfigSections(kv);

          // [安全] 纵深防御：未鉴权读取时，绝不返回敏感配置段（如 ai）
          if (!configIsAdmin) {
            for (const s of SENSITIVE_SECTIONS) {
              delete allConfig[s];
            }
          }

          return jsonResponse({
            links,
            categories: sanitizedCategories,
            configs: allConfig,
          }, 200, corsHeaders);
        }

        await Promise.all(requestedSections.map(async (section) => {
          // [安全] 未鉴权时跳过敏感段（ai），其余正常返回（不破坏前端匿名批量加载）
          if (!configIsAdmin && SENSITIVE_SECTIONS.has(section)) return;
          const val = await readConfigSection(kv, section);
          const configKey = section === 'mastodon' ? 'ticker' : section;
          configMap[configKey] = val || {};
        }));

        return jsonResponse(configMap, 200, corsHeaders);
      }

      if (CONFIG_SECTIONS.includes(getConfig)) {
        const sectionVal = await readConfigSection(kv, getConfig);
        const defaults = {
          website: { passwordExpiry: { value: 1, unit: 'week' } },
        };
        return jsonResponse(sectionVal || defaults[getConfig] || {}, 200, corsHeaders);
      }

      if (getConfig === 'favicon') {
        const domain = url.searchParams.get('domain');
        if (!domain) {
          return jsonResponse({ error: 'Domain parameter is required' }, 400, corsHeaders);
        }
        const cachedIcon = await kv.get(`favicon:${domain}`);
        return jsonResponse({ icon: cachedIcon || null, cached: !!cachedIcon }, 200, corsHeaders);
      }

      if (getConfig === 'categories') {
        const data = await kv.get(STORAGE_KEYS.CATEGORIES_CONFIG_KEY);
        const categories = data ? JSON.parse(data) : [];
        const sanitized = categories.map(({ password, ...rest }) => ({
          ...rest,
          hasPassword: !!(password && password.trim() !== '')
        }));
        return jsonResponse(sanitized, 200, corsHeaders);
      }

      let unlockedCategories = new Set();
      const providedPassword = getAuthToken(request);
      const isAdmin = await verifyAuth({
        providedPassword,
        serverPassword: env.PASSWORD,
        kv,
      });

      if (!isAdmin) {
        unlockedCategories = await readVerifiedCategoryTokens(env, request, url);
      }

      if (getConfig === 'links') {
        const categoriesData = await kv.get(STORAGE_KEYS.CATEGORIES_CONFIG_KEY);
        const categories = categoriesData ? JSON.parse(categoriesData) : [];

        if (category) {
          const cat = categories.find(c => c.id === category);
          if (!cat) {
            return jsonResponse({ error: '分类不存在' }, 404, corsHeaders);
          }

          const hasPassword = cat.password && cat.password.trim() !== '';
          let isUnlocked = unlockedCategories.has(category);
          let categoryToken = null;

          if (categoryPassword && hasPassword && !isUnlocked && !isAdmin) {
            const passwordValid = await verifyCategoryPassword(categoryPassword, cat.password);
            if (passwordValid) {
              isUnlocked = true;
              const expiresAt = Date.now() + CATEGORY_TOKEN_TTL_MS;
              categoryToken = await signCategoryToken(env, category, expiresAt);
            } else {
              return jsonResponse({ error: '密码错误' }, 403, corsHeaders);
            }
          }

          if (hasPassword && !isUnlocked && !isAdmin) {
            return jsonResponse({ error: '该分类需要密码访问' }, 403, corsHeaders);
          }

          const data = await kv.get(categoryLinksKey(category));
          const links = data ? JSON.parse(data) : [];
          // 私人书签（isPrivate）：未登录（非管理员）时剔除，与前端可见性一致
          const visibleLinks = isAdmin ? links : links.filter(l => !l.isPrivate);
          const extraHeaders = categoryToken
            ? { ...corsHeaders, 'X-Category-Token': categoryToken }
            : corsHeaders;
          return jsonResponse(visibleLinks, 200, extraHeaders);
        }

        const links = await readAllCategoryLinks(kv, categories, unlockedCategories, isAdmin);
        return jsonResponse(links, 200, corsHeaders);
      }

      // [安全] VULN-01：?key= 直接读取任意 KV key —— 必须认证，且仅允许白名单内的非敏感 key
      if (key) {
        if (!isAdmin) {
          return jsonResponse({ error: '需要密码验证' }, 401, corsHeaders);
        }
        // 关键防线：即使鉴权逻辑将来再次失效，敏感 key 也必须显式拒绝
        if (isDeniedKey(key)) {
          return jsonResponse({ error: 'Forbidden' }, 403, corsHeaders);
        }
        if (!isAllowedKey(key)) {
          return jsonResponse({ error: 'Invalid key' }, 400, corsHeaders);
        }
        if (key === STORAGE_KEYS.CONFIG_KEY) {
          const merged = await mergeAllConfigSections(kv);
          return jsonResponse({ key, value: JSON.stringify(merged) }, 200, corsHeaders);
        }
        const value = await kv.get(key);
        return jsonResponse({ key, value }, 200, corsHeaders);
      }

      if (getConfig === 'true') {
        const categoriesData = await kv.get(STORAGE_KEYS.CATEGORIES_CONFIG_KEY);
        const allCategories = categoriesData ? JSON.parse(categoriesData) : [];

        const sanitizedCategories = allCategories.map(({ password, ...rest }) => ({
          ...rest,
          hasPassword: !!(password && password.trim() !== '')
        }));

        const links = await readAllCategoryLinks(kv, allCategories, unlockedCategories, isAdmin);

        return jsonResponse({
          links,
          categories: sanitizedCategories,
        }, 200, corsHeaders);
      }

      return jsonResponse({ links: [], categories: [] }, 200, corsHeaders);
    }

    if (request.method === 'POST') {
      requestStage = 'post-parse-body';
      const body = await request.json();
      const readOnlyOperations = ['favicon'];
      requestStage = 'post-dispatch';

      if (readOnlyOperations.includes(body.operation) || body.saveConfig === 'favicon') {
        if (body.saveConfig === 'favicon') {
          const providedPassword = getAuthToken(request);
          const isAuthenticated = await verifyAuth({
            providedPassword,
            serverPassword: env.PASSWORD,
            kv,
          });
          if (!isAuthenticated) {
            return jsonResponse({ error: '管理操作需要密码验证' }, 401, corsHeaders);
          }
          const domain = typeof body.domain === 'string' ? body.domain : '';
          const icon = body.icon;
          if (!/^[a-z0-9.-]{1,253}$/i.test(domain) || domain.includes('..')) {
            return jsonResponse({ error: 'Invalid domain' }, 400, corsHeaders);
          }
          if (typeof icon !== 'string' || icon.length === 0 || icon.length > 512 * 1024) {
            return jsonResponse({ error: 'Invalid icon payload' }, 400, corsHeaders);
          }
          await kv.put(`favicon:${domain}`, icon, { expirationTtl: 30 * 24 * 60 * 60 });
          return jsonResponse({ success: true }, 200, corsHeaders);
        }
      }

      requestStage = 'post-auth';
      const providedPassword = getAuthToken(request);
      const isAuthenticated = await verifyAuth({
        providedPassword,
        serverPassword: env.PASSWORD,
        kv,
      });
      authenticatedForError = isAuthenticated;

      if (!isAuthenticated) {
        return jsonResponse({ error: '管理操作需要密码验证' }, 401, corsHeaders);
      }

      if (body.authOnly) {
        requestStage = 'post-auth-only-write';
        await kv.put('last_auth_time', Date.now().toString());
        return jsonResponse({ success: true }, 200, corsHeaders);
      }

      // [安全] 写入路径同样拒绝敏感 key，防止误覆盖鉴权/TOTP 数据
      if (body.key && isDeniedKey(body.key)) {
        return jsonResponse({ error: 'Forbidden' }, 403, corsHeaders);
      }

      if (CONFIG_SECTIONS.includes(body.saveConfig)) {
        requestStage = `post-config-write:${body.saveConfig}`;
        await kv.put(`config:${body.saveConfig}`, JSON.stringify(body.config));
        return jsonResponse({ success: true }, 200, corsHeaders);
      }

      if (body.saveConfig === 'categories') {
        requestStage = 'post-categories-merge-passwords';
        const mergedCategories = await mergeCategoriesForSave(kv, body.categories);

        requestStage = 'post-categories-write';
        await kv.put(STORAGE_KEYS.CATEGORIES_CONFIG_KEY, JSON.stringify(mergedCategories));
        return jsonResponse({ success: true }, 200, corsHeaders);
      }

      if (body.saveConfig === 'links') {
        requestStage = 'post-links-save';
        if (body.categoryId) {
          await kv.put(categoryLinksKey(body.categoryId), JSON.stringify(body.links));
        } else {
          const cateStr = await kv.get(STORAGE_KEYS.CATEGORIES_CONFIG_KEY);
          const allCats = cateStr ? JSON.parse(cateStr) : [];
          await saveCategoryLinks(kv, body.links, allCats);
        }
        return jsonResponse({ success: true }, 200, corsHeaders);
      }

      if (body.key === STORAGE_KEYS.CONFIG_KEY && body.value) {
        requestStage = 'post-legacy-config-write';
        await kv.put('config', body.value);
        return jsonResponse({ success: true }, 200, corsHeaders);
      }

      if (body.key && body.value && body.key !== STORAGE_KEYS.CONFIG_KEY) {
        requestStage = 'post-key-value-write';
        await kv.put(body.key, body.value);
        return jsonResponse({ success: true }, 200, corsHeaders);
      }

      if (body.links && body.categories) {
        requestStage = 'post-snapshot-links-save';
        await saveCategoryLinks(kv, body.links, body.categories);
        requestStage = 'post-snapshot-categories-merge-passwords';
        const mergedCategories = await mergeCategoriesForSave(kv, body.categories);

        requestStage = 'post-snapshot-categories-write';
        await kv.put(STORAGE_KEYS.CATEGORIES_CONFIG_KEY, JSON.stringify(mergedCategories));
        return jsonResponse({ success: true }, 200, corsHeaders);
      } else if (body.links) {
        requestStage = 'post-links-only-save';
        await saveCategoryLinks(kv, body.links);
        return jsonResponse({ success: true }, 200, corsHeaders);
      } else if (body.categories) {
        requestStage = 'post-categories-only-merge-passwords';
        const mergedCategories = await mergeCategoriesForSave(kv, body.categories);

        requestStage = 'post-categories-only-write';
        await kv.put(STORAGE_KEYS.CATEGORIES_CONFIG_KEY, JSON.stringify(mergedCategories));
        return jsonResponse({ success: true }, 200, corsHeaders);
      }

      requestStage = 'post-invalid-format';
      return jsonResponse({ error: 'Invalid data format' }, 400, corsHeaders);
    }

    return jsonResponse({ error: 'Method Not Allowed' }, 405, corsHeaders);

  } catch (err) {
    // [安全] VULN-04：匿名请求仍只返回请求 ID；已通过管理员鉴权的写入请求返回有限诊断阶段。
    const requestId = crypto.randomUUID();
    console.error(`Storage API error [${requestId}] stage=${requestStage}:`, err);
    const diagnostic = authenticatedForError
      ? {
          stage: err?.stage || requestStage,
          errorType: err?.name || 'Error',
          errorMessage: err?.message ? String(err.message).slice(0, 300) : undefined,
        }
      : {};
    return jsonResponse({
      error: '服务暂时不可用',
      requestId,
      ...diagnostic,
    }, 500, corsHeaders);
  }
}
