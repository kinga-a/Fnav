import { useCallback, useEffect, useState } from 'react';
import { Settings, X, Lock, ChevronDown, ChevronRight, PanelLeftClose, PanelLeftOpen } from 'lucide-react';
import { useCategoriesContext } from '../../contexts/CategoriesContext';
import { useConfigContext } from '../../contexts/ConfigContext';
import { useAuthContext } from '../../contexts/AuthContext';
import { scrollToCategory } from '../../utils/scrollToCategory';
import Icon from '../../../components/Icon';
import { Category } from '../../../types';

interface SidebarProps {
  isOpen: boolean;
  onClose: () => void;
  activeCategoryId: string | null;
  onOpenCatManager: () => void;
  onOpenBackup: () => void;
  onUnlockCategory: (cat: Category) => void;
  isDragging?: boolean;
}

export function Sidebar({
  isOpen,
  onClose,
  activeCategoryId,
  onOpenCatManager,
  onUnlockCategory,
  isDragging = false,
}: SidebarProps) {
  const { categoryTree, expandedCategories, toggleExpand, unlockedCategoryIds } = useCategoriesContext();
  const { showPinnedWebsites, ai } = useConfigContext();
  const { authToken } = useAuthContext();
  const [isCollapsed, setIsCollapsed] = useState(false);
  // 监听视口宽度：DevTools 切响应式时 React 不会自动重渲染，
  // 不加这个会导致从手机视口切到 PC 视口后，内联 transform 残留把侧边栏藏起来
  const [isDesktop, setIsDesktop] = useState(
    typeof window !== 'undefined' ? window.innerWidth >= 1024 : false
  );
  useEffect(() => {
    const onResize = () => setIsDesktop(window.innerWidth >= 1024);
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, []);

  // iOS Safari 对大面积 filter 层和滚动链更敏感；开合动画期间给背景内容降载，关闭动画结束后恢复。
  useEffect(() => {
    if (typeof document === 'undefined') return;
    const root = document.documentElement;
    let timer: number | undefined;

    if (isOpen || isDragging) {
      root.classList.add('fnav-sidebar-moving');
    } else {
      timer = window.setTimeout(() => root.classList.remove('fnav-sidebar-moving'), 360);
    }

    return () => {
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [isOpen, isDragging]);

  const handleCategoryClick = useCallback((cat: Category) => {
    const isLocked = cat.hasPassword && !unlockedCategoryIds.has(cat.id);
    if (isLocked) {
      onUnlockCategory(cat);
      return;
    }

    if (cat.children && cat.children.length > 0) {
      // 有子分类：展开二级 + 滚动到父分类自身书签区块（父分类可能也有自己的书签）；
      // 不关闭侧边栏，移动端保持打开可继续点击二级分类
      toggleExpand(cat.id);
      scrollToCategory(cat.id);
      return;
    }
    scrollToCategory(cat.id);
    onClose();
  }, [toggleExpand, onClose, unlockedCategoryIds, onUnlockCategory]);

  const renderCategoryNode = (cat: Category, level: number = 0) => {
    const isExpanded = expandedCategories.has(cat.id);
    const isActive = activeCategoryId === cat.id;
    const hasChildren = cat.children && cat.children.length > 0;
    const isLocked = cat.hasPassword && !unlockedCategoryIds.has(cat.id);

    return (
      <div key={cat.id}>
        <button
          onClick={() => handleCategoryClick(cat)}
          className={`w-full flex items-center cursor-pointer py-2.5 rounded-xl transition-all group ${
            isActive
              ? 'bg-blue-50 dark:bg-blue-900/30 text-blue-600 dark:text-blue-400 font-medium'
              : 'text-slate-600 dark:text-slate-400 hover:bg-slate-50 dark:hover:bg-slate-700'
          } ${isCollapsed ? 'justify-center px-2' : 'px-4'}`}
          style={isCollapsed ? {} : { paddingLeft: `${level * 12 + 16}px` }}
          title={isCollapsed ? cat.name : undefined}
        >
          <div className={`p-1.5 rounded-lg transition-colors flex items-center justify-center shrink-0 ${
            isActive ? 'bg-blue-100 dark:bg-blue-800' : 'bg-slate-100 dark:bg-slate-800'
          }`}>
            {isLocked ? <Lock size={16} className="text-amber-500" /> : <Icon name={cat.icon} size={16} />}
          </div>
          <div className={`flex flex-1 items-center overflow-hidden transition-all ease-in-out ${isCollapsed ? 'max-w-0 opacity-0 ml-0 duration-150' : 'max-w-[200px] opacity-100 ml-3 duration-300 delay-150'}`}>
            <span className="truncate flex-1 text-left">{cat.name}</span>
            {hasChildren && !isLocked && (
              <span className="text-slate-400 ml-2">
                {isExpanded ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
              </span>
            )}
            {isActive && <div className="w-1.5 h-1.5 rounded-full bg-blue-500 ml-2 shrink-0"></div>}
          </div>
        </button>

        {hasChildren && isExpanded && !isCollapsed && !isLocked && (
          <div className="space-y-1 mt-1">
            {(cat.children ?? []).map(child => renderCategoryNode(child, level + 1))}
          </div>
        )}
      </div>
    );
  };

  const MOBILE_SIDEBAR_WIDTH = 256;

  // 桌面端由 lg:static 布局；移动端开合只使用 transform，手势拖动中的跟手位移由 AppLayout 直接写 DOM。
  const getTransform = () => {
    if (isDesktop) return undefined;
    return isOpen ? 'translate3d(0, 0, 0)' : `translate3d(-${MOBILE_SIDEBAR_WIDTH}px, 0, 0)`;
  };

  const overlayOpacity = isOpen ? 0.5 : 0;

  return (
    <>
      {/* 遮罩层 - 仅移动端，点击关闭。
          注意：不能条件卸载此元素——iOS Safari 下瞬间移除 fixed 全屏层
          会在底部安全区留下残影（WebKit 合成层不重绘）。改为常驻 DOM，
          用背景色过渡淡入淡出，透明时禁用指针事件 */}
      <div
        className="fnav-sidebar-overlay fixed inset-0 z-20 bg-black lg:hidden"
        style={{
          opacity: overlayOpacity,
          transition: isDragging ? 'none' : 'opacity 0.28s ease',
          pointerEvents: overlayOpacity > 0 ? 'auto' : 'none',
        }}
        onClick={onClose}
      />

      {/* 侧边栏 */}
      <aside
        className={`fnav-sidebar fixed lg:static inset-y-0 left-0 z-30 ${isCollapsed ? 'w-16' : 'w-64 lg:w-48 xl:w-64'} bg-white dark:bg-slate-800 border-r border-slate-200 dark:border-slate-700 flex flex-col overflow-x-hidden`}
        style={{
          transform: getTransform(),
          transition: isDragging ? 'none' : 'transform 0.34s cubic-bezier(0.22, 1, 0.36, 1)',
        }}
      >
        {/* 头部 */}
        <div className="h-16 flex items-center justify-center relative border-b border-slate-100 dark:border-slate-700 shrink-0 transition-all duration-300">
          <span
            className={`text-xl font-bold bg-gradient-to-r from-blue-500 to-purple-500 bg-clip-text text-transparent flex items-center h-full whitespace-nowrap overflow-hidden transition-all ease-in-out ${
              isCollapsed ? 'max-w-0 opacity-0 duration-150' : 'max-w-[200px] opacity-100 duration-300 delay-150'
            }`}
          >
            {ai?.sidebarNavigationName || ai?.navigationName || 'F-Nav'}
          </span>
          {isCollapsed && (
            <button onClick={() => setIsCollapsed(false)} className="hidden lg:flex absolute p-1.5 rounded-lg hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-500 transition-colors" title="展开侧边栏">
              <PanelLeftOpen size={20} />
            </button>
          )}
          {!isCollapsed && (
            <button onClick={() => setIsCollapsed(true)} className="hidden lg:flex absolute right-4 p-1.5 rounded-lg hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-500 transition-colors" title="折叠侧边栏">
              <PanelLeftClose size={18} />
            </button>
          )}
          <button onClick={onClose} className="lg:hidden absolute right-4 p-1 rounded hover:bg-slate-100 dark:hover:bg-slate-800">
            <X size={18} />
          </button>
        </div>

        {/* 内容 */}
        <div className="fnav-sidebar-scroll flex-1 overflow-y-auto p-4 space-y-1 scrollbar-hide">
          {showPinnedWebsites && (
            <button
              onClick={() => {
                scrollToCategory('pinned');
                onClose();
              }}
              className={`w-full flex items-center py-3 rounded-xl transition-all cursor-pointer ${
                activeCategoryId === 'pinned'
                  ? 'bg-blue-50 dark:bg-blue-900/30 text-blue-600 dark:text-blue-400 font-medium'
                  : 'text-slate-600 dark:text-slate-400 hover:bg-slate-50 dark:hover:bg-slate-700'
              } ${isCollapsed ? 'justify-center px-2' : 'px-4'}`}
              title={isCollapsed ? '置顶网站' : undefined}
            >
              <div className="p-1 shrink-0"><Icon name="LayoutGrid" size={18} /></div>
              <span className={`whitespace-nowrap overflow-hidden text-left transition-all ease-in-out ${isCollapsed ? 'max-w-0 opacity-0 ml-0 duration-150' : 'max-w-[200px] opacity-100 ml-3 duration-300 delay-150'}`}>置顶网站</span>
            </button>
          )}

          <div className={`flex items-center justify-between px-4 transition-all duration-300 overflow-hidden ${isCollapsed ? 'h-0 opacity-0 mt-0 mb-0' : 'h-10 mt-4 mb-2 opacity-100'}`}>
            <span className="text-xs font-semibold text-slate-400 uppercase tracking-wider whitespace-nowrap">分类目录</span>
            {authToken && (
              <button
                onClick={onOpenCatManager}
                className="p-1 text-slate-400 hover:text-blue-500 hover:bg-slate-100 dark:hover:bg-slate-700 rounded transition-colors"
                title="管理分类"
              >
                <Settings size={14} />
              </button>
            )}
          </div>
          <div className={`mx-2 border-b border-slate-100 dark:border-slate-700/50 transition-all duration-300 ${isCollapsed ? 'mb-4 mt-2' : 'mb-0 mt-0 h-0 border-transparent opacity-0'}`}></div>

          {categoryTree.map(cat => renderCategoryNode(cat, 0))}
        </div>

        <div className="flex-shrink-0" />
      </aside>
    </>
  );
}
