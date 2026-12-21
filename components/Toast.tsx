import React, { useState, useEffect } from 'react';
import { Check, X, AlertTriangle, Info } from 'lucide-react';

export type ToastType = 'success' | 'error' | 'warning' | 'info';

export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface ToastOptions {
  duration?: number;
  action?: ToastAction;
}

interface ToastProps {
  message: string;
  type?: ToastType;
  duration?: number;
  action?: ToastAction | undefined;
  onClose?: () => void;
}

interface ToastItem {
  id: string;
  message: string;
  type: ToastType;
  duration: number;
  action?: ToastAction | undefined;
}

const Toast: React.FC<ToastProps> = ({ message, type = 'info', duration = 2000, action, onClose }) => {
  const [isExiting, setIsExiting] = useState(false);

  useEffect(() => {
    if (duration > 0) {
      const timer = setTimeout(() => {
        setIsExiting(true);
        setTimeout(onClose || (() => {}), 300);
      }, duration);
      return () => clearTimeout(timer);
    }
    return undefined;
  }, [duration, onClose]);

  const handleClose = () => {
    setIsExiting(true);
    setTimeout(onClose || (() => {}), 300);
  };

  const getConfig = () => {
    switch (type) {
      case 'success':
        return {
          icon: <Check size={18} strokeWidth={3} className="text-white" />,
          iconBg: 'bg-emerald-500',
          barColor: 'bg-emerald-400',
          shadow: 'shadow-emerald-500/15',
        };
      case 'error':
        return {
          icon: <X size={18} strokeWidth={3} className="text-white" />,
          iconBg: 'bg-red-500',
          barColor: 'bg-red-400',
          shadow: 'shadow-red-500/15',
        };
      case 'warning':
        return {
          icon: <AlertTriangle size={18} strokeWidth={3} className="text-white" />,
          iconBg: 'bg-amber-500',
          barColor: 'bg-amber-400',
          shadow: 'shadow-amber-500/15',
        };
      case 'info':
      default:
        return {
          icon: <Info size={18} strokeWidth={3} className="text-white" />,
          iconBg: 'bg-blue-500',
          barColor: 'bg-blue-400',
          shadow: 'shadow-blue-500/15',
        };
    }
  };

  const config = getConfig();

  return (
    <div
      role="status"
      aria-live={type === 'error' ? 'assertive' : 'polite'}
      className={`
        toast-item pointer-events-auto relative flex w-full items-start gap-3 rounded-2xl border
        bg-white/95 px-3.5 py-3 pr-10 backdrop-blur-2xl backdrop-saturate-150
        border-slate-200/80 dark:bg-slate-800/95 dark:border-slate-700/70
        shadow-xl shadow-slate-900/10 ${config.shadow}
        ${isExiting ? 'toast-exit' : ''}
      `}
    >
      <div className={`mt-0.5 flex h-7 w-7 flex-shrink-0 items-center justify-center rounded-full ${config.iconBg} shadow-sm`}>
        {config.icon}
      </div>
      <div className="min-w-0 flex-1">
        <div className="break-words text-[13px] font-medium leading-snug text-slate-700 dark:text-slate-200 sm:text-sm">
          {message}
        </div>
        {action && (
          <button
            onClick={() => {
              action.onClick();
              handleClose();
            }}
            className="mt-2 rounded-lg bg-slate-900 px-2.5 py-1 text-xs font-semibold text-white transition-colors hover:bg-slate-700 dark:bg-white dark:text-slate-900 dark:hover:bg-slate-200"
          >
            {action.label}
          </button>
        )}
      </div>
      <button
        onClick={handleClose}
        className="absolute right-1.5 top-1.5 rounded-lg p-1 text-slate-300 transition-colors hover:bg-slate-100 hover:text-slate-500 dark:text-slate-600 dark:hover:bg-slate-700/50 dark:hover:text-slate-400"
        aria-label="关闭通知"
      >
        <X size={14} />
      </button>
      {duration > 0 && (
        <div className="absolute bottom-0 left-3 right-3 h-0.5 rounded-full overflow-hidden opacity-50">
          <div
            className={`h-full ${config.barColor}`}
            style={{ animation: `toastProgress ${duration}ms linear forwards` }}
          />
        </div>
      )}
    </div>
  );
};

export const ToastContainer: React.FC<{ toasts: ToastItem[]; onRemove: (id: string) => void }> = ({ toasts, onRemove }) => {
  return (
    <div className="pointer-events-none fixed inset-x-0 top-[max(env(safe-area-inset-top),0.75rem)] z-[9999] flex justify-center px-3">
      <div className="flex w-full max-w-[24rem] flex-col items-stretch gap-2">
        {toasts.map((toast) => (
          <Toast
            key={toast.id}
            message={toast.message}
            type={toast.type}
            duration={toast.duration}
            action={toast.action}
            onClose={() => onRemove(toast.id)}
          />
        ))}
      </div>
    </div>
  );
};

class ToastManager {
  private static instance: ToastManager;
  private listeners: Array<(toasts: ToastItem[]) => void> = [];
  private toasts: ToastItem[] = [];

  static getInstance(): ToastManager {
    if (!ToastManager.instance) {
      ToastManager.instance = new ToastManager();
    }
    return ToastManager.instance;
  }

  subscribe(listener: (toasts: ToastItem[]) => void) {
    this.listeners.push(listener);
    listener(this.toasts);
  }

  unsubscribe(listener: (toasts: ToastItem[]) => void) {
    this.listeners = this.listeners.filter(l => l !== listener);
  }

  private notify() {
    this.listeners.forEach(listener => listener(this.toasts));
  }

  add(
    message: string,
    type: ToastType = 'info',
    durationOrOptions: number | ToastOptions = 2000,
    action?: ToastAction,
  ): string {
    const options = typeof durationOrOptions === 'number'
      ? { duration: durationOrOptions, action }
      : durationOrOptions;
    const id = Date.now().toString() + Math.random().toString(36);
    const toast: ToastItem = {
      id,
      message,
      type,
      duration: options.duration ?? 2000,
      action: options.action,
    };
    this.toasts.push(toast);
    if (this.toasts.length > 3) this.toasts = this.toasts.slice(-3);
    this.notify();
    return id;
  }

  remove(id: string) {
    this.toasts = this.toasts.filter(toast => toast.id !== id);
    this.notify();
  }

  success(message: string, options?: number | ToastOptions) {
    return this.add(message, 'success', options);
  }

  error(message: string, options?: number | ToastOptions) {
    return this.add(message, 'error', options);
  }

  warning(message: string, options?: number | ToastOptions) {
    return this.add(message, 'warning', options);
  }

  info(message: string, options?: number | ToastOptions) {
    return this.add(message, 'info', options);
  }
}

export const useToast = () => {
  const [toasts, setToasts] = React.useState<ToastItem[]>([]);

  React.useEffect(() => {
    const manager = ToastManager.getInstance();
    const handler = (currentToasts: ToastItem[]) => {
      setToasts([...currentToasts]);
    };
    manager.subscribe(handler);
    return () => {
      manager.unsubscribe(handler);
    };
  }, []);

  const removeToast = React.useCallback((id: string) => {
    ToastManager.getInstance().remove(id);
  }, []);

  const showToast = React.useCallback((message: string, type: ToastType, options?: number | ToastOptions) => {
    return ToastManager.getInstance().add(message, type, options);
  }, []);

  return {
    toasts,
    removeToast,
    success: (message: string, options?: number | ToastOptions) => showToast(message, 'success', options),
    error: (message: string, options?: number | ToastOptions) => showToast(message, 'error', options),
    warning: (message: string, options?: number | ToastOptions) => showToast(message, 'warning', options),
    info: (message: string, options?: number | ToastOptions) => showToast(message, 'info', options),
  };
};

export const toast = ToastManager.getInstance();

export default Toast;
