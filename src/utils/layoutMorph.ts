const CARD_SELECTOR = '[data-morph-card]';
const GRID_SELECTOR = '.grid';
const CONTENT_SELECTOR = '.link-main, .icon-main';
const MORPHING_CLASS = 'card-layout-morphing';
const MORPHED_CLASS = 'card-layout-morphed';
const DURATION = 520;
const EASING = 'cubic-bezier(.22, 1, .36, 1)';

interface CardSnapshot {
  rect: DOMRect;
  radius: number;
}

interface PendingMorph {
  token: number;
  reduced: boolean;
  cards: Map<HTMLElement, CardSnapshot>;
  grids: Map<HTMLElement, DOMRect>;
}

interface GridMorphTarget {
  grid: HTMLElement;
  oldHeight: number;
  newHeight: number;
}

interface CardMorphTarget {
  card: HTMLElement;
  oldState: CardSnapshot;
  newRect: DOMRect;
  endRadius: number;
  content: HTMLElement | null;
}

let pending: PendingMorph | null = null;
let sequence = 0;
let cleanupTimer: number | null = null;
let fallbackTimer: number | null = null;
const activeAnimations = new Set<Animation>();

function prefersReducedMotion() {
  return typeof window !== 'undefined'
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

function radiusOf(element: HTMLElement) {
  const value = Number.parseFloat(getComputedStyle(element).borderTopLeftRadius);
  return Number.isFinite(value) ? value : 16;
}

function gridOf(card: HTMLElement) {
  return card.closest<HTMLElement>(GRID_SELECTOR);
}

function trackAnimation(animation: Animation) {
  // 已 finish 但仍处于 fill: both 的动画也必须保留句柄，
  // 收尾或下一次切换时统一 cancel，避免 getAnimations() 残留。
  activeAnimations.add(animation);
  return animation;
}

function clearTimers() {
  if (cleanupTimer !== null) {
    window.clearTimeout(cleanupTimer);
    cleanupTimer = null;
  }
  if (fallbackTimer !== null) {
    window.clearTimeout(fallbackTimer);
    fallbackTimer = null;
  }
}

function cancelTrackedAnimations() {
  activeAnimations.forEach((animation) => {
    try {
      animation.cancel();
    } catch {
      // 动画可能已经结束或节点已卸载，cancel 是幂等清理。
    }
  });
  activeAnimations.clear();
}

function removeMorphingClass() {
  if (typeof document !== 'undefined') {
    document.documentElement.classList.remove(MORPHING_CLASS);
  }
}

/**
 * 在 React 提交新视图前缓存当前已挂载卡片及其网格。
 * 快速连续切换时先读取正在运行的动画视觉矩形，再取消旧动画，
 * 这样下一段 FLIP 会从用户当前看到的位置继续。
 */
export function captureCardRects() {
  if (typeof document === 'undefined') return;

  clearTimers();

  const root = document.documentElement;
  const reduced = prefersReducedMotion();
  const cards = new Map<HTMLElement, CardSnapshot>();
  const grids = new Map<HTMLElement, DOMRect>();

  if (!reduced) {
    document.querySelectorAll<HTMLElement>(CARD_SELECTOR).forEach((card) => {
      if (!card.isConnected) return;

      const rect = card.getBoundingClientRect();
      if (rect.width <= 1 || rect.height <= 1) return;

      cards.set(card, { rect, radius: radiusOf(card) });
      card.dataset.layoutMorphSeen = 'true';

      const grid = gridOf(card);
      if (grid && !grids.has(grid) && grid.querySelector(CARD_SELECTOR)) {
        const gridRect = grid.getBoundingClientRect();
        if (gridRect.height > 1) grids.set(grid, gridRect);
      }
    });
  }

  cancelTrackedAnimations();

  sequence += 1;
  pending = { token: sequence, reduced, cards, grids };

  // 首次由用户触发视图切换后，避免移除动画锁时重播卡片入场动画。
  root.classList.add(MORPHED_CLASS);
  root.classList.add(MORPHING_CLASS);

  // 正常情况下 useLayoutEffect 会在 React commit 后立即播放；
  // 若调用方状态未变化或提交异常，也不能把全局锁永久留下。
  fallbackTimer = window.setTimeout(() => {
    if (pending?.token === sequence) pending = null;
    fallbackTimer = null;
    removeMorphingClass();
  }, 700);
}

function animateGridHeight(grid: HTMLElement, oldHeight: number, newHeight: number) {
  if (Math.abs(oldHeight - newHeight) < 2) return;

  const animation = grid.animate(
    [
      { height: `${oldHeight}px` },
      { height: `${newHeight}px` },
    ],
    { duration: DURATION, easing: EASING, fill: 'both' },
  );
  trackAnimation(animation);
}

/**
 * React 提交 compact/detailed 后，在 useLayoutEffect 中调用。
 * 同一 keyed DOM 节点通过 Map 命中，只处理当前仍挂载且有有效尺寸的卡片。
 */
export function playCardMorph() {
  if (typeof document === 'undefined') return;

  if (fallbackTimer !== null) {
    window.clearTimeout(fallbackTimer);
    fallbackTimer = null;
  }

  const snapshot = pending;
  pending = null;
  const root = document.documentElement;

  if (!snapshot) {
    removeMorphingClass();
    return;
  }

  root.classList.add(MORPHED_CLASS);

  if (snapshot.reduced || prefersReducedMotion() || snapshot.cards.size === 0) {
    removeMorphingClass();
    return;
  }

  // 先批量读取最终布局，再统一创建 WAAPI，避免“读布局—写动画”交替触发强制同步布局。
  const gridTargets: GridMorphTarget[] = [];
  snapshot.grids.forEach((oldRect, grid) => {
    if (!grid.isConnected) return;
    const newHeight = grid.getBoundingClientRect().height;
    if (newHeight > 1 && Math.abs(oldRect.height - newHeight) >= 2) {
      gridTargets.push({ grid, oldHeight: oldRect.height, newHeight });
    }
  });

  const cardTargets: CardMorphTarget[] = [];
  snapshot.cards.forEach((oldState, card) => {
    if (!card.isConnected) return;

    const newRect = card.getBoundingClientRect();
    if (newRect.width <= 1 || newRect.height <= 1) return;

    cardTargets.push({
      card,
      oldState,
      newRect,
      endRadius: radiusOf(card),
      content: card.querySelector<HTMLElement>(CONTENT_SELECTOR),
    });
  });

  gridTargets.forEach(({ grid, oldHeight, newHeight }) => {
    animateGridHeight(grid, oldHeight, newHeight);
  });

  cardTargets.forEach(({ card, oldState, newRect, endRadius, content }) => {
    const oldRect = oldState.rect;
    const deltaX = oldRect.left - newRect.left;
    const deltaY = oldRect.top - newRect.top;
    const scaleX = oldRect.width / newRect.width;
    const scaleY = oldRect.height / newRect.height;

    const hasSurfaceMotion =
      Math.abs(deltaX) > 0.5
      || Math.abs(deltaY) > 0.5
      || Math.abs(scaleX - 1) > 0.01
      || Math.abs(scaleY - 1) > 0.01
      || Math.abs(oldState.radius - endRadius) > 0.5;

    if (hasSurfaceMotion) {
      // 起始圆角位于未缩放的局部坐标系中，需要按缩放比反算。
      const startHorizontalRadius = `${oldState.radius / scaleX}px`;
      const startVerticalRadius = `${oldState.radius / scaleY}px`;
      const endRadiusValue = `${endRadius}px`;

      const cardAnimation = card.animate(
        [
          {
            transform: `translate(${deltaX}px, ${deltaY}px) scale(${scaleX}, ${scaleY})`,
            borderTopLeftRadius: `${startHorizontalRadius} ${startVerticalRadius}`,
            borderTopRightRadius: `${startHorizontalRadius} ${startVerticalRadius}`,
            borderBottomLeftRadius: `${startHorizontalRadius} ${startVerticalRadius}`,
            borderBottomRightRadius: `${startHorizontalRadius} ${startVerticalRadius}`,
            offset: 0,
          },
          {
            transform: 'translate(0px, 0px) scale(1, 1)',
            borderTopLeftRadius: endRadiusValue,
            borderTopRightRadius: endRadiusValue,
            borderBottomLeftRadius: endRadiusValue,
            borderBottomRightRadius: endRadiusValue,
            offset: 1,
          },
        ],
        { duration: DURATION, easing: EASING, fill: 'both' },
      );
      trackAnimation(cardAnimation);
    }

    if (content) {
      const contentAnimation = content.animate(
        [
          {
            opacity: 0,
            transform: 'translateY(3px) scale(.985)',
            offset: 0,
          },
          {
            opacity: 0,
            transform: 'translateY(0) scale(1)',
            offset: 0.34,
          },
          {
            opacity: 1,
            transform: 'translateY(0) scale(1)',
            offset: 1,
          },
        ],
        { duration: DURATION, easing: 'linear', fill: 'both' },
      );
      trackAnimation(contentAnimation);
    }
  });

  cleanupTimer = window.setTimeout(() => {
    cleanupTimer = null;
    cancelTrackedAnimations();
    removeMorphingClass();
  }, DURATION + 80);
}

/** dnd-kit 开始拖拽或外部需要打断形变时调用，避免 WAAPI transform 与拖拽 transform 冲突。 */
export function cancelCardMorph() {
  if (typeof window === 'undefined') return;

  clearTimers();
  pending = null;
  cancelTrackedAnimations();
  removeMorphingClass();
}

if (typeof window !== 'undefined') {
  window.addEventListener('pagehide', cancelCardMorph);
}
