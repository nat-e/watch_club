import {useEffect, useRef, useState} from 'react';

/**
 * The end of a list that loads page by page, which loads the next page while it's in view. After
 * a failure, it tries again when it scrolls back into view.
 */
export function LoadMore({
  loadMore,
  loadedPages,
}: {
  /** Loads the next page, unless one is loading */
  loadMore: () => void;
  /** The number of pages loaded so far, which tells when one more loaded */
  loadedPages: number;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [isVisible, setIsVisible] = useState(false);
  useEffect(() => {
    const element = ref.current;
    if (!element) {
      return;
    }
    // A screen ahead, so the next page is there before the User reaches the end
    const observer = new IntersectionObserver(
      ([entry]) => {
        setIsVisible(entry?.isIntersecting ?? false);
      },
      {rootMargin: '100% 0px'},
    );
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, []);

  // Again after each page, as the end may still be in view, but not after a failure: the same
  // number of pages stays loaded until the end scrolls back into view
  useEffect(() => {
    if (isVisible && loadedPages > 0) {
      loadMore();
    }
  }, [isVisible, loadMore, loadedPages]);

  return <div ref={ref} />;
}
