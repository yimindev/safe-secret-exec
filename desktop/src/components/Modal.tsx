import { useEffect, useId, useRef, type ReactNode } from "react";
import { X } from "lucide-react";

interface ModalProps {
  open: boolean;
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  maxWidthClass?: string;
}

export function Modal({
  open,
  title,
  onClose,
  children,
  footer,
  maxWidthClass = "max-w-lg",
}: ModalProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  if (!open) {
    return null;
  }

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      onClose={(e) => {
        e.currentTarget.returnValue = "";
        onClose();
      }}
      className={`m-auto w-[calc(100%-2rem)] ${maxWidthClass} overflow-hidden rounded-xl border border-slate-200 bg-white p-0 text-slate-900 shadow-xl`}
    >
      <div className="flex max-h-[88vh] flex-col">
        <div className="flex shrink-0 items-center justify-between border-b border-slate-200/80 px-5 py-3">
          <h1 id={titleId} className="text-base font-semibold text-slate-900">
            {title}
          </h1>
          <button
            type="button"
            onClick={onClose}
            aria-label="关闭弹窗"
            className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700 focus-visible:outline-2 focus-visible:outline-emerald-600"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto overscroll-none px-5 py-3.5">
          {children}
        </div>
        {footer && (
          <div className="shrink-0 border-t border-slate-200/80 bg-white px-5 py-3">
            {footer}
          </div>
        )}
      </div>
    </dialog>
  );
}
