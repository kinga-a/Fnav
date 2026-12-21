import React, { createContext, useContext, useReducer, useCallback, useMemo, useRef, useEffect } from 'react';
import { LinkItem, Category } from '../../types';
import { STORAGE_KEYS, API_ENDPOINTS } from '../constants';
import { useAuthContext } from './AuthContext';
import { toast } from '../../components/Toast';
import { fetchWithRetry } from '../utils/httpRetry';

// --- Types ---
interface LinksState {
  links: LinkItem[];
  syncStatus: 'idle' | 'saving' | 'saved' | 'error';
}

type LinksAction =
  | { type: 'SET_LINKS'; payload: LinkItem[] }
  | { type: 'ADD_LINK'; payload: LinkItem }
  | { type: 'UPDATE_LINK'; payload: LinkItem }
  | { type: 'DELETE_LINK'; payload: string }
  | { type: 'DELETE_LINKS'; payload: Set<string> }
  | { type: 'SET_SYNC_STATUS'; payload: LinksState['syncStatus'] };

interface LinksContextValue extends LinksState {
  initLinks: (links: LinkItem[]) => void;
  addLink: (data: Omit<LinkItem, 'id' | 'createdAt'>) => void;
  updateLink: (link: LinkItem) => void;
  deleteLink: (id: string) => void;
  deleteLinks: (ids: Set<string>) => void;
  updateLinks: (links: LinkItem[]) => void;
  setLinksAndSync: (links: LinkItem[], categories: Category[]) => void;
  pinnedLinks: LinkItem[];
  getLinksByCategory: (categoryId: string) => LinkItem[];
}

// --- Reducer ---
function linksReducer(state: LinksState, action: LinksAction): LinksState {
  switch (action.type) {
    case 'SET_LINKS':
      return { ...state, links: action.payload };
    case 'ADD_LINK':
      return { ...state, links: [action.payload, ...state.links] };
    case 'UPDATE_LINK':
      return { ...state, links: state.links.map(l => l.id === action.payload.id ? action.payload : l) };
    case 'DELETE_LINK':
      return { ...state, links: state.links.filter(l => l.id !== action.payload) };
    case 'DELETE_LINKS':
      return { ...state, links: state.links.filter(l => !action.payload.has(l.id)) };
    case 'SET_SYNC_STATUS':
      return { ...state, syncStatus: action.payload };
    default:
      return state;
  }
}

// --- Context ---
const LinksContext = createContext<LinksContextValue | null>(null);

// --- Provider ---
export function LinksProvider({ children }: { children: React.ReactNode }) {
  const [state, dispatch] = useReducer(linksReducer, {
    links: [],
    syncStatus: 'idle',
  });

  const { authToken, logout } = useAuthContext();

  // 防抖定时器与最近一次待同步快照
  const syncTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pendingSyncRef = useRef<{ links: LinkItem[]; categories: Category[] } | null>(null);
  const syncGenerationRef = useRef(0);

  const initLinks = useCallback((links: LinkItem[]) => {
    dispatch({ type: 'SET_LINKS', payload: links });
  }, []);

  const addLink = useCallback((data: Omit<LinkItem, 'id' | 'createdAt'>) => {
    const newLink: LinkItem = {
      ...data,
      id: `${Date.now()}-${Math.random().toString(36).substring(2, 11)}`,
      createdAt: Date.now(),
    };
    dispatch({ type: 'ADD_LINK', payload: newLink });
    toast.success(`已添加书签「${data.title}」`);
  }, []);

  const updateLink = useCallback((link: LinkItem) => {
    dispatch({ type: 'UPDATE_LINK', payload: link });
    toast.success(`已更新书签「${link.title}」`);
  }, []);

  const deleteLink = useCallback((id: string) => {
    dispatch({ type: 'DELETE_LINK', payload: id });
    toast.success('书签已删除');
  }, []);

  const deleteLinks = useCallback((ids: Set<string>) => {
    dispatch({ type: 'DELETE_LINKS', payload: ids });
    toast.success(`已删除 ${ids.size} 个书签`);
  }, []);

  const updateLinks = useCallback((links: LinkItem[]) => {
    dispatch({ type: 'SET_LINKS', payload: links });
  }, []);

  const flushSync = useCallback(async () => {
    const pending = pendingSyncRef.current;
    if (!pending || !authToken) return;

    const generation = syncGenerationRef.current;
    dispatch({ type: 'SET_SYNC_STATUS', payload: 'saving' });

    const retryLatest = () => {
      void flushSync();
    };

    try {
      const res = await fetchWithRetry(API_ENDPOINTS.STORAGE, {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          'Authorization': `Bearer ${authToken}`,
        },
        body: JSON.stringify(pending),
        retries: 3,
        baseDelayMs: 800,
        maxDelayMs: 5000,
        timeoutMs: 15000,
        retryNonIdempotent: true,
      });

      // 期间已有更新的快照进入队列，本次结果不能覆盖最新状态
      if (generation !== syncGenerationRef.current) return;

      if (res.status === 401) {
        pendingSyncRef.current = null;
        dispatch({ type: 'SET_SYNC_STATUS', payload: 'idle' });
        logout();
        toast.error('登录已在其他设备生效，本设备已退出登录');
        return;
      }

      if (!res.ok) {
        dispatch({ type: 'SET_SYNC_STATUS', payload: 'error' });
        const retryable = [408, 425, 429, 500, 502, 503, 504].includes(res.status);
        toast.error(
          retryable
            ? '云端暂时不可用，本次修改尚未确认保存，可重试同步'
            : '同步被服务器拒绝，请重试；若刷新后数据回退，请检查云端存储状态',
          {
            duration: 0,
            action: { label: '重试', onClick: retryLatest },
          },
        );
        return;
      }

      pendingSyncRef.current = null;
      dispatch({ type: 'SET_SYNC_STATUS', payload: 'saved' });
      setTimeout(() => {
        if (generation === syncGenerationRef.current) {
          dispatch({ type: 'SET_SYNC_STATUS', payload: 'idle' });
        }
      }, 2000);
    } catch (error) {
      if (generation !== syncGenerationRef.current) return;
      console.error('Sync links failed:', error);
      dispatch({ type: 'SET_SYNC_STATUS', payload: 'error' });
      toast.error('网络超时或连接失败，修改仍保留在本机，可重试同步', {
        duration: 0,
        action: { label: '重试', onClick: retryLatest },
      });
    }
  }, [authToken, logout]);

  // 网络恢复后自动尝试发送仍保留的快照
  useEffect(() => {
    const handleOnline = () => {
      if (pendingSyncRef.current && authToken) void flushSync();
    };
    window.addEventListener('online', handleOnline);
    return () => window.removeEventListener('online', handleOnline);
  }, [authToken, flushSync]);

  useEffect(() => {
    const handleBeforeUnload = (event: BeforeUnloadEvent) => {
      if (pendingSyncRef.current) {
        event.preventDefault();
        event.returnValue = '';
      }
    };
    window.addEventListener('beforeunload', handleBeforeUnload);
    return () => window.removeEventListener('beforeunload', handleBeforeUnload);
  }, []);

  // 防抖同步到云端：500ms 内多次修改只发最后一次全量快照
  const setLinksAndSync = useCallback((links: LinkItem[], categories: Category[]) => {
    const validLinks = links.filter(l => l.id && l.id.trim() !== '');
    const snapshot = { links: validLinks, categories };

    dispatch({ type: 'SET_LINKS', payload: validLinks });
    localStorage.setItem(STORAGE_KEYS.LOCAL_STORAGE_KEY, JSON.stringify(snapshot));

    if (!authToken) return;

    pendingSyncRef.current = snapshot;
    syncGenerationRef.current += 1;

    if (syncTimeoutRef.current) clearTimeout(syncTimeoutRef.current);
    dispatch({ type: 'SET_SYNC_STATUS', payload: 'saving' });

    syncTimeoutRef.current = setTimeout(() => {
      void flushSync();
    }, 500);
  }, [authToken, flushSync]);

  // 过滤私人书签：未登录时隐藏
  const visibleLinks = useMemo(() => {
    if (authToken) return state.links;
    return state.links.filter(link => !link.isPrivate);
  }, [state.links, authToken]);

  const pinnedLinks = useMemo(() => {
    const pinned = visibleLinks.filter(l => l.pinned);
    return [...pinned].sort((a, b) => {
      const weightDiff = (b.weight ?? 0) - (a.weight ?? 0);
      if (weightDiff !== 0) return weightDiff;
      return (a.pinnedOrder ?? 0) - (b.pinnedOrder ?? 0);
    });
  }, [visibleLinks]);

  const getLinksByCategory = useCallback((categoryId: string) => {
    return visibleLinks
      .filter(l => l.categoryId === categoryId)
      .sort((a, b) => {
        const weightDiff = (b.weight ?? 0) - (a.weight ?? 0);
        if (weightDiff !== 0) return weightDiff;
        return (a.order ?? 0) - (b.order ?? 0);
      });
  }, [visibleLinks]);

  const contextValue = useMemo(
    () => ({
      ...state,
      initLinks,
      addLink, updateLink, deleteLink, deleteLinks, updateLinks,
      setLinksAndSync,
      pinnedLinks,
      getLinksByCategory,
    }),
    [state, initLinks, addLink, updateLink, deleteLink, deleteLinks, updateLinks, setLinksAndSync, pinnedLinks, getLinksByCategory],
  );

  return (
    <LinksContext.Provider value={contextValue}>
      {children}
    </LinksContext.Provider>
  );
}

// --- Hook ---
export function useLinksContext() {
  const ctx = useContext(LinksContext);
  if (!ctx) throw new Error('useLinksContext must be used within LinksProvider');
  return ctx;
}
