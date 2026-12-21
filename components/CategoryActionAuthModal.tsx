import React, { useState } from 'react';
import { Lock, Loader2, X } from 'lucide-react';

interface CategoryActionAuthModalProps {
  isOpen: boolean;
  onClose: () => void;
  onVerify: (password: string) => Promise<boolean>;
  onVerified: () => void;
  actionType: 'edit' | 'delete';
  categoryName: string;
}

const ACTION_TEXT: Record<CategoryActionAuthModalProps['actionType'], string> = {
  edit: '编辑',
  delete: '删除',
};

const CategoryActionAuthModal: React.FC<CategoryActionAuthModalProps> = ({
  isOpen,
  onClose,
  onVerify,
  onVerified,
  actionType,
  categoryName,
}) => {
  const [password, setPassword] = useState('');
  const [error, setError] = useState('');
  const [isLoading, setIsLoading] = useState(false);

  if (!isOpen) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!password.trim() || isLoading) return;

    setIsLoading(true);
    setError('');

    try {
      const verified = await onVerify(password.trim());
      if (!verified) {
        setError('密码错误，请重试');
        return;
      }

      setPassword('');
      onVerified();
      onClose();
    } catch {
      setError('验证失败，请重试');
    } finally {
      setIsLoading(false);
    }
  };

  return (
    <div className="fixed inset-0 z-[60] modal-center flex items-center justify-center p-4 bg-black/60 backdrop-blur-sm">
      <div className="bg-white dark:bg-slate-800 rounded-2xl shadow-2xl w-full max-w-sm overflow-hidden border border-slate-200 dark:border-slate-700 p-6 relative">
        <button
          type="button"
          onClick={onClose}
          className="absolute top-4 right-4 p-1 hover:bg-slate-100 dark:hover:bg-slate-700 rounded-full"
          aria-label="关闭验证弹窗"
        >
          <X size={20} className="text-slate-400" />
        </button>

        <div className="flex flex-col items-center mb-6">
          <div className="w-14 h-14 bg-amber-100 dark:bg-amber-900/30 rounded-full flex items-center justify-center mb-4 text-amber-600 dark:text-amber-400">
            <Lock size={28} />
          </div>
          <h2 className="text-lg font-bold dark:text-white">验证{ACTION_TEXT[actionType]}权限</h2>
          <p className="text-sm text-slate-500 dark:text-slate-400 text-center mt-2">
            请输入管理密码以{ACTION_TEXT[actionType]}「{categoryName}」
          </p>
        </div>

        <form onSubmit={handleSubmit} className="space-y-4">
          <div>
            <input
              type="password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              className="w-full p-3 rounded-xl border border-slate-300 dark:border-slate-600 dark:bg-slate-700 dark:text-white focus:ring-2 focus:ring-amber-500 outline-none transition-all text-center tracking-widest"
              placeholder="管理密码"
              autoFocus
              disabled={isLoading}
            />
          </div>

          {error && (
            <div className="text-red-500 text-sm text-center font-medium animate-pulse">
              {error}
            </div>
          )}

          <button
            type="submit"
            disabled={!password || isLoading}
            className="w-full bg-amber-500 hover:bg-amber-600 disabled:bg-amber-300 text-white font-bold py-3 px-4 rounded-xl transition-colors shadow-lg shadow-amber-500/30 flex items-center justify-center gap-2"
          >
            {isLoading ? <Loader2 size={18} className="animate-spin" /> : `确认${ACTION_TEXT[actionType]}`}
          </button>
        </form>
      </div>
    </div>
  );
};

export default CategoryActionAuthModal;
