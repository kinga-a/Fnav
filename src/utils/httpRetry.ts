export interface RetryInfo {
  attempt: number;
  delayMs: number;
  reason: string;
}

export interface FetchWithRetryOptions extends RequestInit {
  retries?: number;
  baseDelayMs?: number;
  maxDelayMs?: number;
  timeoutMs?: number;
  retryNonIdempotent?: boolean;
  shouldRetryResponse?: (response: Response) => boolean;
  onRetry?: (info: RetryInfo) => void;
}

const RETRYABLE_STATUSES = new Set([408, 425, 429, 500, 502, 503, 504]);

function isRetryableMethod(method: string, retryNonIdempotent?: boolean) {
  return ['GET', 'HEAD', 'OPTIONS'].includes(method) || !!retryNonIdempotent;
}

function wait(ms: number, signal?: AbortSignal | null) {
  return new Promise<void>((resolve, reject) => {
    if (signal?.aborted) {
      reject(signal.reason instanceof Error ? signal.reason : new DOMException('Aborted', 'AbortError'));
      return;
    }

    const timer = setTimeout(() => {
      signal?.removeEventListener('abort', onAbort);
      resolve();
    }, ms);

    const onAbort = () => {
      clearTimeout(timer);
      signal?.removeEventListener('abort', onAbort);
      reject(signal?.reason instanceof Error ? signal.reason : new DOMException('Aborted', 'AbortError'));
    };

    signal?.addEventListener('abort', onAbort, { once: true });
  });
}

export async function fetchWithRetry(
  input: RequestInfo | URL,
  options: FetchWithRetryOptions = {},
): Promise<Response> {
  const {
    retries = 3,
    baseDelayMs = 700,
    maxDelayMs = 5000,
    timeoutMs = 15000,
    retryNonIdempotent = false,
    shouldRetryResponse,
    onRetry,
    signal: externalSignal,
    ...fetchOptions
  } = options;

  const method = (fetchOptions.method || 'GET').toUpperCase();
  const canRetryMethod = isRetryableMethod(method, retryNonIdempotent);
  let attempt = 0;

  // 全量快照保存是幂等的：相同 links/categories 重复 POST 不会产生重复数据。
  // 仅对调用方明确开启的非幂等请求重试。
  while (true) {
    const controller = new AbortController();
    const timeoutTimer = setTimeout(() => {
      controller.abort(new DOMException('Request timeout', 'TimeoutError'));
    }, timeoutMs);

    const onExternalAbort = () => {
      controller.abort(externalSignal?.reason);
    };
    externalSignal?.addEventListener('abort', onExternalAbort, { once: true });

    try {
      const response = await fetch(input, { ...fetchOptions, signal: controller.signal });
      const retryable = shouldRetryResponse
        ? shouldRetryResponse(response)
        : RETRYABLE_STATUSES.has(response.status);

      if (!retryable || !canRetryMethod || attempt >= retries) {
        return response;
      }

      const delayMs = Math.min(maxDelayMs, baseDelayMs * 2 ** attempt) + Math.random() * 180;
      onRetry?.({ attempt: attempt + 1, delayMs, reason: `HTTP ${response.status}` });
      await wait(delayMs, externalSignal);
      attempt += 1;
    } catch (error) {
      if (!canRetryMethod || attempt >= retries || externalSignal?.aborted) {
        throw error;
      }

      const delayMs = Math.min(maxDelayMs, baseDelayMs * 2 ** attempt) + Math.random() * 180;
      onRetry?.({
        attempt: attempt + 1,
        delayMs,
        reason: error instanceof Error ? error.message : 'Network error',
      });
      await wait(delayMs, externalSignal);
      attempt += 1;
    } finally {
      clearTimeout(timeoutTimer);
      externalSignal?.removeEventListener('abort', onExternalAbort);
    }
  }
}
