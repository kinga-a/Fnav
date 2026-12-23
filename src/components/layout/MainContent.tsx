import React, { useEffect, useState, useCallback, useMemo, useRef } from 'react';
import { DndContext, closestCenter } from '@dnd-kit/core';
import { useLinksContext } from '../../contexts/LinksContext';
import { useCategoriesContext } from '../../contexts/CategoriesContext';
import { useConfigContext } from '../../contexts/ConfigContext';
import { useAuthContext } from '../../contexts/AuthContext';
import { STORAGE_KEYS } from '../../constants';
import { useDragSort } from '../../hooks/useDragSort';
import { cancelCardMorph } from '../../utils/layoutMorph';
import { CategorySection } from '../category/CategorySection';
import { PinnedSection } from '../link/PinnedSection';
import { LinkCard } from '../link/LinkCard';
import { BackToTop } from './BackToTop';
import { LinkItem } from '../../../types';

interface MainContentProps {
  searchQuery: string;
  searchResults: LinkItem[];
  isBatchEditMode: boolean;
  selectedLinks: Set<string>;
  onToggleSelection: (id: string) => void;
  onEditLink: (link: LinkItem) => void;
  onDeleteLink: (id: string) => void;
  onContextMenu: (e: React.MouseEvent, link: LinkItem) => void;
  isDragSortMode: boolean;
  isEditMode: boolean;
  onWeightChange: (linkId: string, weight: number) => void;
  isInternal: boolean;
}

export function MainContent({
  searchQuery, searchResults, isBatchEditMode, selectedLinks,
  onToggleSelection, onEditLink, onDeleteLink, onContextMenu,
  isDragSortMode, isEditMode, onWeightChange, isInternal,
}: MainContentProps) {
  const { links = [], pinnedLinks = [], getLinksByCategory } = useLinksContext();
  const { categoryTree = [], unlockedCategoryIds } = useCategoriesContext();
  const { showPinnedWebsites = true, viewMode = 'compact', subcategoryLayout = 'tab' } = useConfigContext();
  const { authToken } = useAuthContext();
  const { sensors, handleDragEnd, handlePinnedDragEnd } = useDragSort();
  const [, setActiveCategory] = useState<string | null>(null);
  const observerRef = useRef<IntersectionObserver | null>(null);

  const safeGetLinksByCategory = useCallback((categoryId: string) => {
    return getLinksByCategory ? getLinksByCategory(categoryId) : [];
  }, [getLinksByCategory]);

  // 过滤搜索结果中的私人书签
  const filteredSearchResults = useMemo(() => {
    if (authToken) return searchResults;
    return searchResults.filter(link => !link.isPrivate);
  }, [searchResults, authToken]);

  // 优化：使用 ref 缓存 sections，避免每次 re-render 都 querySelectorAll
  const sectionsRef = useRef<NodeListOf<Element> | null>(null);

  useEffect(() => {
    // 先断开旧的 observer
    if (observerRef.current) {
      observerRef.current.disconnect();
      observerRef.current = null;
    }

    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            const id = entry.target.id.replace('cat-', '');
            setActiveCategory(id);
          }
        }
      },
      { rootMargin: '-20% 0px -60% 0px' }
    );
    observerRef.current = observer;

    // 使用 setTimeout 将 DOM 查询推迟到渲染完成后
    const timeoutId = setTimeout(() => {
      sectionsRef.current = document.querySelectorAll('[id^="cat-"]');
      sectionsRef.current.forEach(section => observer.observe(section));
    }, 0);

    return () => {
      clearTimeout(timeoutId);
      observer.disconnect();
      observerRef.current = null;
    };
  }, []); // 只在挂载时执行，不依赖 links/categories 变化

  const gridClass = viewMode === 'detailed'
    ? 'grid-cols-2 sm:grid-cols-3 md:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5 2xl:grid-cols-6'
    // 简约模式与分类卡片保持一致：固定 80px 正方形，避免搜索结果格子被拉大成大方块
    : 'grid-cols-[repeat(auto-fill,80px)]';

  if (searchQuery.trim() && isInternal) {
    return (
      <main className="flex-1 overflow-y-auto p-4 lg:p-8 space-y-8">
        <section>
          <h2 className="text-sm font-bold uppercase tracking-wider text-slate-500 dark:text-slate-400 flex items-center gap-2 mb-4">
            搜索结果
            <span className="ml-2 px-2 py-0.5 text-xs font-medium bg-blue-100 dark:bg-blue-900/30 text-blue-600 dark:text-blue-300 rounded-full">
              {filteredSearchResults.length}
            </span>
          </h2>
          <div className={`grid gap-3 ${gridClass}`}>
            {filteredSearchResults.map(link => (
              <LinkCard
                key={link.id}
                link={link}
                viewMode={viewMode}
                isBatchEditMode={isBatchEditMode}
                isSelected={selectedLinks.has(link.id)}
                onToggleSelection={onToggleSelection}
                onEdit={onEditLink}
                onDelete={onDeleteLink}
                onContextMenu={onContextMenu}
                authToken={authToken}
                isEditMode={isEditMode}
                onWeightChange={onWeightChange}
                isDraggable={false}
              />
            ))}
          </div>
          {filteredSearchResults.length === 0 && (
            <p className="text-slate-500 text-center py-12">未找到匹配的链接</p>
          )}
        </section>
      </main>
    );
  }

  return (
    <DndContext
      sensors={sensors}
      collisionDetection={closestCenter}
      onDragStart={() => {
        // 视图形变使用 WAAPI 临时接管卡片 transform；拖拽一开始立即释放，避免和 dnd-kit 冲突。
        cancelCardMorph();

        // 拖拽开始时震动反馈（可在设置中关闭；安卓支持，iOS Safari 不支持会静默忽略）
        if (localStorage.getItem(STORAGE_KEYS.VIBRATION_KEY) !== 'false' && typeof navigator !== 'undefined' && navigator.vibrate) {
          navigator.vibrate(20);
        }
      }}
      onDragEnd={(event) => {
        // 根据被拖动的链接判断走置顶排序还是分类内排序
        const activeLink = links.find(l => l.id === String(event.active.id));
        if (!activeLink) return;
        if (activeLink.pinned) {
          handlePinnedDragEnd(event);
        } else {
          handleDragEnd(event, activeLink.categoryId);
        }
      }}
    >
      <main className="flex-1 overflow-y-auto p-4 lg:p-8 space-y-8">
        {showPinnedWebsites && pinnedLinks.length > 0 && (
          <section id="cat-pinned">
            <PinnedSection
              links={pinnedLinks}
              viewMode={viewMode}
              isBatchEditMode={isBatchEditMode}
              selectedLinks={selectedLinks}
              onToggleSelection={onToggleSelection}
              onEditLink={onEditLink}
              onDeleteLink={onDeleteLink}
              onContextMenu={onContextMenu}
              authToken={authToken}
              isDraggable={isDragSortMode}
              isEditMode={isEditMode}
              onWeightChange={onWeightChange}
            />
          </section>
        )}

        {categoryTree.map(cat => {
          const isLocked = cat.hasPassword && !unlockedCategoryIds.has(cat.id);
          if (isLocked) return null;

          const catLinks = safeGetLinksByCategory(cat.id);
          const subcategoryLinks = cat.children?.flatMap(child => safeGetLinksByCategory(child.id)) || [];

          return (
            <CategorySection
              key={cat.id}
              category={cat}
              links={catLinks}
              subcategoryLinks={subcategoryLinks}
              viewMode={viewMode}
              subcategoryLayout={subcategoryLayout}
              isBatchEditMode={isBatchEditMode}
              selectedLinks={selectedLinks}
              onToggleSelection={onToggleSelection}
              onEditLink={onEditLink}
              onDeleteLink={onDeleteLink}
              onContextMenu={onContextMenu}
              authToken={authToken}
              isDraggable={isDragSortMode}
              isEditMode={isEditMode}
              onWeightChange={onWeightChange}
            />
          );
        })}
        <BackToTop />
      </main>
    </DndContext>
  );
}
