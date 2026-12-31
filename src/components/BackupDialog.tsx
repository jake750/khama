import { useState } from "react";
import { api, asAppError, type Settings } from "../api";
import { errorText, useI18n } from "../i18n";
import { Dialog } from "./Dialog";

const MIN = 8;

/**
 * كلمة سر النسخة الاحتياطية. بلا `file`: تصدير (الكلمة اختيارية، وonPassword يكمل الحفظ).
 * مع `file`: فتح نسخة مشفّرة؛ الكلمة الخاطئة تبقى رسالتها هنا ليعيد المستخدم الكتابة
 */
export function BackupDialog(props: {
  file?: string;
  onPassword?: (password: string | undefined) => void;
  onOpened?: (s: Settings) => void;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const [pw, setPw] = useState("");
  const [show, setShow] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const opening = props.file !== undefined;

  const submit = async () => {
    if (busy || (opening && !pw)) return;
    if (!opening) {
      if (pw && [...pw].length < MIN) return setError(t.errors.backupPasswordShort);
      return props.onPassword?.(pw || undefined);
    }
    setBusy(true);
    try {
      props.onOpened?.(await api.readSettingsFile(props.file!, pw));
    } catch (e) {
      setError(errorText(t, asAppError(e)));
      setBusy(false);
    }
  };

  return (
    <Dialog
      title={opening ? t.backupPwAsk : t.backupPwTitle}
      onClose={props.onClose}
      actions={
        <>
          <button className="btn btn-ghost" onClick={props.onClose}>
            {t.cancel}
          </button>
          <button className="btn btn-primary" disabled={busy || (opening && !pw)} onClick={() => void submit()}>
            {opening ? t.backupOpen : t.backupSave}
          </button>
        </>
      }
    >
      <form
        className="stack-3"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <p className="faint mb-0">{opening ? t.backupPwAskHint : t.backupPwHint}</p>
        <label>
          <span className="field-label">{opening ? t.password : t.backupPwLabel}</span>
          <input
            className="input wide ltr"
            data-autofocus
            type={show ? "text" : "password"}
            autoComplete="off"
            value={pw}
            aria-invalid={!!error}
            onChange={(e) => {
              setPw(e.target.value);
              setError("");
            }}
          />
        </label>
        <label className="row-2 items-center">
          <input type="checkbox" checked={show} onChange={(e) => setShow(e.target.checked)} />
          <span>{t.showPassword}</span>
        </label>
        {error && (
          <p className="error-inline mb-0" role="alert">
            {error}
          </p>
        )}
      </form>
    </Dialog>
  );
}
