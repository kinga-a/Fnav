(() => {
  'use strict';

  const STORAGE_KEY = 'fnav_boot_retry_v1';
  const RETRY_WINDOW_MS = 60_000;
  const MAX_AUTO_RETRIES = 1;

  let started = false;
  let retryScheduled = false;

  function readRetryState() {
    try {
      return JSON.parse(window.sessionStorage.getItem(STORAGE_KEY) || 'null');
    } catch {
      return null;
    }
  }

  function writeRetryState(state) {
    try {
      window.sessionStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch {
      // Storage may be unavailable; the in-memory fallback still prevents loops.
    }
  }

  function clearRetryState() {
    try {
      window.sessionStorage.removeItem(STORAGE_KEY);
    } catch {
      // Ignore storage failures.
    }
  }

  function isModuleLoadMessage(message) {
    return /dynamically imported module|importing a module script failed|error loading .*\.wasm|webassembly|failed to fetch (?:module|wasm|script)|loading chunk/i.test(
      String(message || ''),
    );
  }

  function showFallback(message) {
    if (document.getElementById('fnav-boot-error')) return;

    const wrap = document.createElement('div');
    wrap.id = 'fnav-boot-error';
    Object.assign(wrap.style, {
      position: 'fixed',
      inset: '0',
      zIndex: '9999',
      display: 'grid',
      placeItems: 'center',
      padding: '24px',
      background: '#f6f8fb',
      color: '#0f172a',
      fontFamily:
        '-apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif',
    });

    const card = document.createElement('div');
    Object.assign(card.style, {
      width: 'min(380px, 100%)',
      padding: '28px 24px 24px',
      borderRadius: '18px',
      background: '#ffffff',
      border: '1px solid #e2e8f0',
      boxShadow: '0 18px 42px rgba(15, 23, 42, 0.12)',
      textAlign: 'center',
    });

    const title = document.createElement('h2');
    title.textContent = '页面资源加载失败';
    Object.assign(title.style, {
      margin: '0 0 10px',
      fontSize: '18px',
      fontWeight: '750',
    });

    const description = document.createElement('p');
    description.textContent =
      '静态脚本或 WASM 资源加载被中断。请重新加载；如果使用的是 EdgeOne 预览链接且链接已过期，请从 EdgeOne 控制台重新打开。';
    Object.assign(description.style, {
      margin: '0 0 20px',
      color: '#64748b',
      fontSize: '13px',
      lineHeight: '1.7',
    });

    const detail = document.createElement('p');
    detail.textContent = String(message || '').slice(0, 120);
    Object.assign(detail.style, {
      margin: '-8px 0 18px',
      color: '#94a3b8',
      fontSize: '11px',
      lineHeight: '1.5',
      wordBreak: 'break-all',
    });

    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = '重新加载';
    Object.assign(button.style, {
      width: '100%',
      height: '40px',
      border: '0',
      borderRadius: '12px',
      background: '#2563eb',
      color: '#ffffff',
      fontSize: '14px',
      fontWeight: '700',
      cursor: 'pointer',
    });
    button.addEventListener('click', () => {
      clearRetryState();
      window.location.reload();
    });

    card.append(title, description, detail, button);
    wrap.append(card);
    document.body ? document.body.append(wrap) : document.documentElement.append(wrap);
  }

  function scheduleRetry(reason) {
    if (started || retryScheduled) return;

    const now = Date.now();
    const previous = readRetryState();
    const state =
      previous && now - Number(previous.at || 0) <= RETRY_WINDOW_MS
        ? previous
        : { count: 0, at: now };

    state.count = Number(state.count || 0) + 1;
    state.at = now;
    state.reason = String(reason || '').slice(0, 160);
    writeRetryState(state);

    if (state.count <= MAX_AUTO_RETRIES) {
      retryScheduled = true;
      window.setTimeout(() => window.location.reload(), 350);
      return;
    }

    retryScheduled = true;
    showFallback(state.reason);
  }

  function markStarted() {
    started = true;
    clearRetryState();
  }

  window.addEventListener('TrunkApplicationStarted', markStarted);

  window.addEventListener('TrunkApplicationStartupFailed', (event) => {
    const error = event.detail && event.detail.error;
    scheduleRetry((error && (error.message || error.toString())) || 'WASM 启动失败');
  });

  window.addEventListener(
    'error',
    (event) => {
      if (started) return;
      const target = event.target;
      if (
        target &&
        target.tagName === 'SCRIPT' &&
        target.src &&
        /\/(?:bootstrap-|fnav-rust-web-)[^/]+\.js(?:\?|$)/.test(target.src)
      ) {
        scheduleRetry('入口脚本加载中断');
      }
    },
    true,
  );

  window.addEventListener('unhandledrejection', (event) => {
    if (started) return;
    const reason = event.reason;
    const message = (reason && (reason.message || reason.toString())) || String(reason);
    if (isModuleLoadMessage(message)) {
      scheduleRetry(message);
    }
  });

  const mountTimer = window.setInterval(() => {
    if (document.querySelector('.app')) {
      window.clearInterval(mountTimer);
      markStarted();
    }
  }, 200);

  window.setTimeout(() => window.clearInterval(mountTimer), 30_000);
})();
