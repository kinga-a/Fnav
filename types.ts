export interface LinkItem {
  id: string;
  title: string;
  url: string;
  icon?: string | undefined;
  description?: string | undefined;
  categoryId: string;
  createdAt: number;
  pinned?: boolean | undefined;
  pinnedOrder?: number | undefined;
  order?: number | undefined;
  weight?: number | undefined;
  iconType?: string | undefined;
  iconConfig?: Record<string, unknown> | undefined;
  customIconUrl?: string | undefined;
  edgeoneBlobUrl?: string | undefined;
  cloudflareR2Url?: string | undefined;
  isPrivate?: boolean | undefined; // 私人书签
}

export type LinkSaveInput = Omit<LinkItem, 'id' | 'createdAt'> & {
  id?: string | undefined;
  createdAt?: number | undefined;
};

export interface Category {
  id: string;
  name: string;
  icon: string;
  password?: string | undefined;
  hasPassword?: boolean | undefined;
  clearPassword?: boolean | undefined;
  parentId?: string | undefined;
  isSubcategory?: boolean | undefined;
  weight?: number | undefined;
  children?: Category[] | undefined;
}

export interface CategoryWithChildren extends Category {
  children: CategoryWithChildren[];
}

export interface AppState {
  links: LinkItem[];
  categories: Category[];
  darkMode: boolean;
}

export type ViewMode = 'compact' | 'detailed';
export type SubcategoryLayout = 'vertical' | 'tab';

export interface AppViewConfig {
  mode?: ViewMode | undefined;
  defaultMode?: ViewMode | undefined;
}

export interface AppUIConfig {
  showPinnedWebsites?: boolean | undefined;
  darkMode?: boolean | null | undefined;
  subcategoryLayout?: SubcategoryLayout | undefined;
}

export interface AppConfig {
  view?: AppViewConfig | undefined;
  ui?: AppUIConfig | undefined;
  ai?: AIConfig | undefined;
  website?: WebsiteConfig | undefined;
  webdav?: WebDavConfig | undefined;
  search?: SearchConfig | undefined;
  icon?: IconConfig | undefined;
  ticker?: TickerConfig | undefined;
  weather?: WeatherConfig | undefined;
  mastodon?: TickerConfig | undefined;
  preferences?: Record<string, unknown> | undefined;
}

export interface WebDavConfig {
  url: string;
  path?: string;
  username: string;
  password: string;
  backupPassword?: string;
  enabled: boolean;
}

export interface AIProviderConfig {
  apiKey: string;
  baseUrl: string;
  model: string;
}

export interface AIConfig {
  provider: AIProvider;
  apiKey: string;
  baseUrl: string;
  model: string;
  providers?: Partial<Record<AIProvider, AIProviderConfig>> | undefined;
  websiteTitle?: string | undefined;
  faviconUrl?: string | undefined;
  navigationName?: string | undefined;
  sidebarNavigationName?: string | undefined;
  defaultViewMode?: ViewMode | undefined;
}

// 图标获取方式类型
export type IconSourceType = 'faviconextractor' | 'google' | 'customapi' | 'customurl' | 'upload-edgeone' | 'upload-cloudflare' | 'xinac' | 'origin';

// 图标配置
export interface IconConfig {
  source: IconSourceType;
  cacheEnabled?: boolean;
  faviconextractor?: {
    enabled: boolean;
  };
  google?: {
    enabled: boolean;
    apiKey?: string;
  };
  customapi?: {
    enabled: boolean;
    url: string;
    headers?: Record<string, string>;
  };
  customurl?: {
    enabled: boolean;
    url: string;
  };
}

// 密码过期时间单位
export type PasswordExpiryUnit = 'day' | 'week' | 'month' | 'year' | 'permanent';

// 密码过期时间配置
export interface PasswordExpiryConfig {
  value: number; // 数值
  unit: PasswordExpiryUnit; // 单位
}

// 网站配置
export interface WebsiteConfig {
  passwordExpiry: PasswordExpiryConfig;
}

// 搜索模式类型
export type SearchMode = 'internal' | 'external' | 'hybrid';

// 搜索引擎/搜索来源配置
export interface SearchEngine {
  id: string;
  name: string;
  url: string;
  icon?: string | undefined;
  enabled?: boolean | undefined;
  createdAt?: number | undefined;
}

// 搜索来源配置
export type SearchSourceConfig = SearchEngine;
export type ExternalSearchSource = SearchEngine;

// 搜索配置
export interface SearchConfig {
  mode: SearchMode;
  externalSources: SearchEngine[];
  defaultEngine?: string | undefined;
  selectedSource?: SearchEngine | null | undefined;
  customEngineUrl?: string | undefined;
  customEngineIcon?: string | undefined;
}

// 天气服务商
export type WeatherProvider =
  | 'jinrishici'
  | 'qweather'
  | 'openweather'
  | 'visualcrossing'
  | 'accuweather';

export type WeatherUnit = 'celsius' | 'fahrenheit';

// 天气配置
export interface WeatherConfig {
  enabled: boolean;
  city?: string | undefined;
  apiKey?: string | undefined;
  provider?: WeatherProvider | undefined;
  unit?: WeatherUnit | undefined;
  qweatherHost?: string | undefined;
  qweatherApiKey?: string | undefined;
  qweatherLocation?: string | undefined;
  openweatherApiKey?: string | undefined;
  openweatherCity?: string | undefined;
  visualcrossingApiKey?: string | undefined;
  visualcrossingLocation?: string | undefined;
  accuweatherApiKey?: string | undefined;
  accuweatherLocation?: string | undefined;
}

// Mastodon/Ticker 配置
export interface MastodonConfig {
  enabled: boolean;
  instance: string;
  account: string;
  maxItems: number;
}

export type TickerSource = 'mastodon' | 'memos' | 'custom' | 'jinrishici' | 'hitokoto';

export interface TickerConfig {
  enabled: boolean;
  source: TickerSource;
  mastodonInstance?: string;
  mastodonUsername?: string;
  mastodonLimit?: number;
  mastodonExcludeReplies?: boolean;
  mastodonExcludeReblogs?: boolean;
  memosHost?: string;
  memosToken?: string;
  memosCreator?: string;
  memosLimit?: number;
  memosVisibility?: 'PUBLIC' | 'PROTECTED' | 'PRIVATE';
  customItems?: string[];
  jinrishiciUrl?: string;
  hitokotoUrl?: string;
}
// AI Provider 类型
export type AIProvider = 'google' | 'gemini' | 'openai' | 'claude' | 'custom';

// 默认分类
export const DEFAULT_CATEGORIES: Category[] = [
  { id: 'common', name: '常用推荐', icon: 'Star' },
];

// 初始链接数据
export const INITIAL_LINKS: LinkItem[] = [
  {
    id: '1',
    title: '百度',
    url: 'https://www.baidu.com',
    icon: 'https://www.baidu.com/favicon.ico',
    categoryId: 'common',
    createdAt: Date.now(),
  },
  {
    id: '2',
    title: 'GitHub',
    url: 'https://github.com',
    icon: 'https://github.com/favicon.ico',
    categoryId: 'common',
    createdAt: Date.now(),
  },
  {
    id: '3',
    title: 'Google',
    url: 'https://www.google.com',
    icon: 'https://www.google.com/favicon.ico',
    categoryId: 'common',
    createdAt: Date.now(),
  },
  {
    id: '4',
    title: 'YouTube',
    url: 'https://www.youtube.com',
    icon: 'https://www.youtube.com/favicon.ico',
    categoryId: 'common',
    createdAt: Date.now(),
  },  
  {
    id: '5',
    title: '本项目',
    url: 'https://github.com/kinga-a/F-nav',
    icon: 'https://github.com/favicon.ico',
    categoryId: 'common',
    createdAt: Date.now(),
  },
];
