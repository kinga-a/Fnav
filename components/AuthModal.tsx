import React, { useState, useEffect } from 'react';
import { Lock, ArrowRight, Loader2, X } from 'lucide-react';
import { toast } from './Toast';

interface AuthModalProps {
  isOpen: boolean;
  onLogin: (password: string, totp?: string) => Promise<{ ok: boolean; error?: string; recovery?: string }>;
  onClose: () => void;
  totpEnabled?: boolean;
}

const EXIT_MS = 200;

const AuthModal: React.FC<AuthModalProps> = ({ isOpen, onLogin, onClose, totpEnabled = false }) => {
  const [password, setPassword] = useState('');
  const [totp, setTotp] = useState('');
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState('');

  // 关闭时延迟卸载，保留淡出动画
  const [mounted, setMounted] = useState(isOpen);
  const [closing, setClosing] = useState(false);
  useEffect(() => {
    if (isOpen) {
      setMounted(true);
      setClosing(false);
    } else if (mounted) {
      setClosing(true);
      const t = setTimeout(() => { setMounted(false); setClosing(false); }, EXIT_MS);
      return () => clearTimeout(t);
    }
    return undefined;
  }, [isOpen, mounted]);

  if (!mounted) return null;

  const handleLogin = async () => {
    if (!password || isLoading) return;
    if (totpEnabled && !/^\d{6}$/.test(totp.trim())) {
      setError('请输入 6 位动态验证码');
      return;
    }
    setIsLoading(true);
    setError('');

    try {
      const result = await onLogin(password, totp.trim());
      if (result.ok) {
        setPassword('');
        setTotp('');
        if (result.recovery) {
          // [安全] 使用恢复码登录后已轮换，需向用户展示新恢复码并提醒保存
          toast.success(`登录成功，两步验证仍开启。新恢复码：${result.recovery}（仅显示一次，请妥善保存）`);
        } else {
          toast.success('登录成功');
        }
        onClose();
      } else {
        setError(result.error || '密码错误或无法连接服务器');
      }
    } catch (e) {
      setError('登录请求失败，请检查网络');
    } finally {
      setIsLoading(false);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter') {
      handleLogin();
    }
  };

  return (
    <div className={`fixed inset-0 z-[100] flex items-center justify-center p-4 bg-slate-900/80 backdrop-blur-md transition-opacity duration-200 ${!closing ? 'modal-overlay' : ''} ${closing ? 'opacity-0' : 'opacity-100'}`}>
      <div className={`bg-white dark:bg-slate-800 rounded-2xl shadow-2xl w-full max-w-sm overflow-hidden border border-slate-200 dark:border-slate-700 relative transition-all duration-200 ${!closing ? 'modal-panel' : ''} ${closing ? 'opacity-0 translate-y-3 scale-95' : 'opacity-100 translate-y-0 scale-100'}`}>
        {/* 关闭按钮 */}
        <button
          type="button"
          onClick={onClose}
          className="absolute top-4 right-4 p-1.5 hover:bg-slate-100 dark:hover:bg-slate-700 rounded-full transition-colors z-10"
          title="关闭"
        >
          <X className="w-5 h-5 text-slate-400 hover:text-slate-600 dark:hover:text-slate-300" />
        </button>

        <div className="p-8">
          <div className="flex flex-col items-center mb-6">
            <div className="w-16 h-16 bg-blue-100 dark:bg-blue-900/30 rounded-full flex items-center justify-center mb-4 text-blue-600 dark:text-blue-400">
              <Lock size={32} />
            </div>
            <h2 className="text-xl font-bold dark:text-white">身份验证</h2>
            <p className="text-sm text-slate-500 dark:text-slate-400 text-center mt-2">
              请输入部署时设置的 PASSWORD 以同步数据
            </p>
          </div>

          <div className="space-y-4">
            <div>
              <input
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                onKeyDown={handleKeyDown}
                className="w-full p-3 rounded-xl border border-slate-300 dark:border-slate-600 dark:bg-slate-700 dark:text-white focus:ring-2 focus:ring-blue-500 outline-none transition-all text-center tracking-widest"
                placeholder="访问密码"
                autoFocus
              />
            </div>

            {totpEnabled && (
              <div>
                <input
                  type="text"
                  inputMode="numeric"
                  autoComplete="one-time-code"
                  maxLength={6}
                  value={totp}
                  onChange={(e) => setTotp(e.target.value.replace(/\D/g, ''))}
                  onKeyDown={handleKeyDown}
                  className="w-full p-3 rounded-xl border border-slate-300 dark:border-slate-600 dark:bg-slate-700 dark:text-white focus:ring-2 focus:ring-blue-500 outline-none transition-all text-center text-lg tracking-[0.5em]"
                  placeholder="两步验证码"
                />
                <p className="text-xs text-slate-400 text-center mt-1.5">
                  请输入验证器 App 中的 6 位动态码（忘记可用恢复码登录）
                </p>
              </div>
            )}

            {error && (
              <div className="text-red-500 text-sm text-center font-medium">
                {error}
              </div>
            )}

            <button
              type="button"
              onClick={handleLogin}
              disabled={isLoading || !password || (totpEnabled && totp.trim().length !== 6)}
              className="w-full bg-blue-600 hover:bg-blue-700 disabled:opacity-50 disabled:cursor-not-allowed text-white font-bold py-3 px-4 rounded-xl transition-colors shadow-lg shadow-blue-500/30 flex items-center justify-center gap-2 cursor-pointer"
            >
              {isLoading ? <Loader2 className="animate-spin" /> : <>解锁进入 <ArrowRight size={18} /></>}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};

export default AuthModal;
