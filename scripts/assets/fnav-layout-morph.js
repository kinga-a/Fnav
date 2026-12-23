/*
 * Fnav bookmark layout morph.
 *
 * The reference LeiBox collection-layout-morph demo animates a fixed set of
 * tiles between list/card/pack coordinates. Fnav has responsive, keyed grids
 * with a variable number of bookmarks, so this controller uses FLIP geometry
 * for the real card nodes and animates grid height at the same time.
 *
 * Pack view is intentionally not ported. Only list (detailed) and card
 * (compact) are supported.
 */
(() => {
  if (window.__fnavLayoutMorph) return;
  window.__fnavLayoutMorph = true;

  const CARD_SELECTOR = '.link-card';
  const GRID_SELECTOR = '.grid';
  const TRIGGER_SELECTOR = '.view-toggle button, .segmented-control button';
  const MORPH_CLASS = 'fnav-layout-morphing';
  const MORPHED_CLASS = 'fnav-view-morphed';
  const DURATION = 520;
  const EASING = 'cubic-bezier(.22, 1, .36, 1)';

  /** @type {null | {
   * from: string | null,
   * cards: Map<Element, {rect: DOMRect, radius: number}>,
   * grids: Map<Element, DOMRect>
   * }} */
  let snapshot = null;
  let watchFrame = 0;
  const gridAnimations = new WeakMap();

  const reducedMotion = () =>
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  function currentMode() {
    const card = document.querySelector(CARD_SELECTOR);
    if (!card) return null;
    if (card.classList.contains('compact')) return 'card';
    if (card.classList.contains('detailed')) return 'list';
    return null;
  }

  function radiusOf(element) {
    const value = Number.parseFloat(getComputedStyle(element).borderTopLeftRadius);
    return Number.isFinite(value) ? value : 16;
  }

  function gridOf(card) {
    return card.closest(GRID_SELECTOR);
  }

  function captureBeforeSwitch(event) {
    const trigger = event.target instanceof Element
      ? event.target.closest(TRIGGER_SELECTOR)
      : null;
    if (!trigger || reducedMotion()) return;
    if (trigger.classList.contains('active')) return;

    const fromMode = currentMode();
    if (!fromMode) return;

    const cards = [...document.querySelectorAll(CARD_SELECTOR)].filter((element) => {
      const rect = element.getBoundingClientRect();
      return element.isConnected && rect.width > 1 && rect.height > 1;
    });

    const gridSet = new Set();
    const cardEntries = new Map();

    for (const card of cards) {
      cardEntries.set(card, {
        rect: card.getBoundingClientRect(),
        radius: radiusOf(card),
      });
      const grid = gridOf(card);
      if (grid) gridSet.add(grid);
    }

    const gridEntries = new Map();
    for (const grid of gridSet) {
      if (grid.querySelector(CARD_SELECTOR)) {
        gridEntries.set(grid, grid.getBoundingClientRect());
      }
    }

    snapshot = {
      from: fromMode,
      cards: cardEntries,
      grids: gridEntries,
    };

    // Kill CSS enter/height transitions before Leptos swaps the class so the
    // post-update rects are final layout rects rather than transition states.
    document.documentElement.classList.add(MORPH_CLASS);
    startModeWatcher(fromMode);
  }

  function startModeWatcher(fromMode) {
    window.cancelAnimationFrame(watchFrame);
    const startedAt = performance.now();

    const tick = () => {
      if (!snapshot) return;

      const nextMode = currentMode();
      if (nextMode && nextMode !== fromMode) {
        playMorph();
        return;
      }

      if (performance.now() - startedAt < 600) {
        watchFrame = window.requestAnimationFrame(tick);
      } else {
        snapshot = null;
        document.documentElement.classList.remove(MORPH_CLASS);
      }
    };

    watchFrame = window.requestAnimationFrame(tick);
  }

  function animateGridHeight(grid, oldRect, newHeight) {
    if (!grid || Math.abs(oldRect.height - newHeight) < 2) return;

    const previous = gridAnimations.get(grid);
    if (previous) previous.cancel();

    const animation = grid.animate(
      [
        { height: `${oldRect.height}px` },
        { height: `${newHeight}px` },
      ],
      { duration: DURATION, easing: EASING, fill: 'both' },
    );

    gridAnimations.set(grid, animation);
    animation.onfinish = () => {
      animation.cancel();
      if (gridAnimations.get(grid) === animation) gridAnimations.delete(grid);
    };
  }

  function playMorph() {
    window.cancelAnimationFrame(watchFrame);
    const activeSnapshot = snapshot;
    snapshot = null;

    if (!activeSnapshot) return;

    const to = currentMode();
    const shouldAnimate =
      to &&
      activeSnapshot.from &&
      to !== activeSnapshot.from &&
      !reducedMotion() &&
      activeSnapshot.cards.size > 0;

    if (!shouldAnimate) {
      document.documentElement.classList.remove(MORPH_CLASS);
      return;
    }

    document.documentElement.classList.add(MORPHED_CLASS);
    const animations = [];

    for (const [grid, oldRect] of activeSnapshot.grids) {
      if (!grid.isConnected) continue;
      animateGridHeight(grid, oldRect, grid.getBoundingClientRect().height);
    }

    for (const [card, oldState] of activeSnapshot.cards) {
      if (!card.isConnected) continue;

      const oldRect = oldState.rect;
      const newRect = card.getBoundingClientRect();
      if (newRect.width < 2 || newRect.height < 2) continue;

      const deltaX = oldRect.left - newRect.left;
      const deltaY = oldRect.top - newRect.top;
      const scaleX = oldRect.width / newRect.width;
      const scaleY = oldRect.height / newRect.height;

      const hasMovement =
        Math.abs(deltaX) > 0.5 ||
        Math.abs(deltaY) > 0.5 ||
        Math.abs(scaleX - 1) > 0.01 ||
        Math.abs(scaleY - 1) > 0.01;

      card.getAnimations().forEach((animation) => animation.cancel());

      if (hasMovement) {
        const endRadius = radiusOf(card);
        const startHorizontalRadius = oldState.radius / scaleX;
        const startVerticalRadius = oldState.radius / scaleY;
        const radiusStart =
          `${startHorizontalRadius}px ${startVerticalRadius}px`;

        const cardAnimation = card.animate(
          [
            {
              transform:
                `translate(${deltaX}px, ${deltaY}px) scale(${scaleX}, ${scaleY})`,
              borderTopLeftRadius: radiusStart,
              borderTopRightRadius: radiusStart,
              borderBottomLeftRadius: radiusStart,
              borderBottomRightRadius: radiusStart,
              offset: 0,
            },
            {
              transform: 'translate(0, 0) scale(1, 1)',
              borderTopLeftRadius: `${endRadius}px`,
              borderTopRightRadius: `${endRadius}px`,
              borderBottomLeftRadius: `${endRadius}px`,
              borderBottomRightRadius: `${endRadius}px`,
              offset: 1,
            },
          ],
          { duration: DURATION, easing: EASING, fill: 'both' },
        );
        animations.push(cardAnimation);
      }

      // Real bookmark text cannot reflow like the reference skeleton bars.
      // Fade the inner content out while the card surface itself morphs, then
      // reveal the final compact/list content near the end of the motion.
      const main = card.querySelector('.link-main');
      if (main) {
        main.getAnimations().forEach((animation) => animation.cancel());
        const contentAnimation = main.animate(
          [
            { opacity: 0, transform: 'translateY(3px) scale(.985)', offset: 0 },
            { opacity: 0, transform: 'translateY(0) scale(1)', offset: 0.34 },
            { opacity: 1, transform: 'translateY(0) scale(1)', offset: 1 },
          ],
          { duration: DURATION, easing: 'linear', fill: 'both' },
        );
        animations.push(contentAnimation);
      }
    }

    window.setTimeout(() => {
      document.documentElement.classList.remove(MORPH_CLASS);
      for (const animation of animations) {
        if (animation.playState === 'finished') animation.cancel();
      }
    }, DURATION + 80);
  }

  document.addEventListener('click', captureBeforeSwitch, true);

  window.addEventListener('pagehide', () => {
    window.cancelAnimationFrame(watchFrame);
    snapshot = null;
    document.documentElement.classList.remove(MORPH_CLASS);
  });
})();
