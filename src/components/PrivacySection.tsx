import { useEffect, useState } from "react";
import { api, asAppError, type Contact, type Protection, type Settings, type StoredData } from "../api";
import { formatBytes } from "../format";
import { errorText, numLocale, useI18n } from "../i18n";
import { logError } from "../log";
import type { Toast } from "../toast";
import { useConfirm } from "./Dialog";
import { Icon } from "./Icon";
import { Hint } from "./Hint";
import { Segmented, Toggle } from "./Segmented";

const PROTECT_ICON = { on: "check", partial: "info", off: "minus", missing: "minus", failed: "alert" } as const;

const DAY = 24 * 60 * 60 * 1000;

/** «الخصوصية والأمان»: ما يُحفظ على الجهاز، ومن يتصل به التطبيق، ومسح كل ذلك */
export function PrivacySection(props: { settings: Settings; update: (p: Partial<Settings>) => void; toast: Toast; onCookies: () => void }) {
  const { t, lang } = useI18n();
  const [contacts, setContacts] = useState<Contact[] | null>(null);
  const [checks, setChecks] = useState<Protection[] | null>(null);
  const { settings: s, update } = props;
  const [stored, setStored] = useState<StoredData | null>(null);
  const [cookies, setCookies] = useState(0);
  const [confirmNode, confirm] = useConfirm();

  useEffect(() => {
    let alive = true;
    api
      .storedData()
      .then((d) => alive && setStored(d))
      .catch(logError("storedData"));
    api
      .savedCookies()
      .then((c) => alive && setCookies(c?.sites.length ?? 0))
      .catch(logError("savedCookies"));
    return () => {
      alive = false;
    };
  }, [s.historyDays]);

  /** مدة أقصر تحذف القديم فورًا: نقول كم قبلها */
  const keepFor = async (days: number) => {
    if (days) {
      const old = await api
        .getHistory()
        .then((h) => h.filter((e) => e.date < Date.now() - days * DAY).length)
        .catch(() => 0);
      if (old && !(await confirm(t.keepHistoryAsk(days), t.keepHistoryBody(old), t.remove))) return;
    }
    update({ historyDays: days });
  };

  const erase = async () => {
    if (!(await confirm(t.eraseTitle, t.eraseBody, t.eraseOk))) return;
    try {
      await api.eraseAllData();
      localStorage.clear();
      // كل ما في الذاكرة (البطاقات، الإعدادات القديمة) يذهب معه
      location.reload();
    } catch (e) {
      props.toast(errorText(t, asAppError(e)));
    }
  };

  return (
    <section className="card settings-section" id="set-privacy" data-section="privacy">
      {confirmNode}
      <div>
        <h2>{t.secPrivacy}</h2>
        <Hint text={t.privacyIntro} />
      </div>
      <div>
        <div className="setting-row">
          <Toggle
            checked={s.stripLocation}
            onChange={(stripLocation) => update({ stripLocation })}
            title={t.stripLocation}
            hint={t.stripLocationHint}
          />
        </div>
        <div className="setting-row">
          <div>
            <div>{t.keepHistory}</div>
            <Hint className="hint-plain" text={t.keepHistoryHint} />
          </div>
          <Segmented<string>
            label={t.keepHistory}
            value={String(s.historyDays)}
            onChange={(v) => void keepFor(Number(v))}
            options={[0, 7, 30, 90].map((d) => ({ value: String(d), label: d ? t.days(d) : t.keepForever }))}
          />
        </div>
        <div className="setting-row">
          <div>
            <div>{t.keepCookies}</div>
            <Hint className="hint-plain" text={t.keepCookiesHint} />
          </div>
          <Segmented<string>
            label={t.keepCookies}
            value={String(s.cookiesDays)}
            onChange={(v) => update({ cookiesDays: Number(v) })}
            options={[0, 7, 30, 90].map((d) => ({ value: String(d), label: d ? t.days(d) : t.keepUntilDeleted }))}
          />
        </div>
        <div className="setting-row">
          <Toggle
            checked={s.allowLocalNetwork}
            onChange={(allowLocalNetwork) => update({ allowLocalNetwork })}
            title={t.allowLocal}
            hint={t.allowLocalHint}
          />
        </div>
        <div className="setting-row column">
          <div>{t.storedTitle}</div>
          <dl className="stored-list">
            <div>
              <dt>{t.tabHistory}</dt>
              <dd>{stored ? t.historyCount(stored.history) : "…"}</dd>
            </div>
            <div>
              <dt>{t.cookiesTitle}</dt>
              <dd>
                {t.cookieSitesCount(cookies)}{" "}
                <button className="hint-more" onClick={props.onCookies}>
                  {t.storedManage}
                </button>
              </dd>
            </div>
            <div>
              <dt>{t.storedTemp}</dt>
              <dd>{stored ? formatBytes(t, stored.tempBytes) : "…"}</dd>
            </div>
            <div>
              <dt>{t.storedLog}</dt>
              <dd>{stored ? formatBytes(t, stored.logBytes) : "…"}</dd>
            </div>
          </dl>
        </div>
        <details
          className="tech fs-meta"
          onToggle={(e) => {
            if (!e.currentTarget.open) return;
            setChecks(null);
            api
              .protections()
              .then(setChecks)
              .catch((err) => props.toast(errorText(t, asAppError(err))));
          }}
        >
          <summary>{t.protectTitle}</summary>
          <p className="mt-2" role="status">
            {checks ? t.protectCount(checks.filter((c) => c.state === "on").length, checks.length) : t.protectChecking}
          </p>
          {checks && (
            <ul className="protect-list mt-2 mb-2">
              {checks.map(({ id, state }) => (
                <li key={id} data-state={state}>
                  <Icon name={PROTECT_ICON[state]} size={16} />
                  <span>{t.protectNames[id]}</span>
                  <b>{t.protectStates[state]}</b>
                  {t.protectNotes[`${id}.${state}`] && <small>{t.protectNotes[`${id}.${state}`]}</small>}
                </li>
              ))}
            </ul>
          )}
        </details>
        <details
          className="tech fs-meta"
          onToggle={(e) => {
            if (e.currentTarget.open) api.connections().then(setContacts).catch(logError("connections"));
          }}
        >
          <summary>{t.connectsTitle}</summary>
          <ul className="mt-2">
            {t.connectsList.map((x) => (
              <li key={x}>{x}</li>
            ))}
          </ul>
          <h3 className="fs-meta mt-2">{t.contactsTitle}</h3>
          <Hint className="hint-plain" text={t.contactsHint} />
          {contacts && !contacts.length && <p className="faint">{t.contactsNone}</p>}
          {!!contacts?.length && (
            <>
              <dl className="stored-list mt-2">
                {contacts.map((c) => (
                  <div key={`${c.host} ${c.why}`}>
                    <dt className="ltr">{c.host}</dt>
                    <dd>
                      {t.contactWhy[c.why]} · {t.contactTimes(c.count)} ·{" "}
                      {new Date(c.last).toLocaleString(numLocale(lang), {
                        day: "numeric",
                        month: "short",
                        hour: "numeric",
                        minute: "2-digit",
                      })}
                    </dd>
                  </div>
                ))}
              </dl>
              <button
                className="btn mt-2 mb-2"
                onClick={() =>
                  api
                    .clearConnections()
                    .then(() => setContacts([]))
                    .catch((e) => props.toast(errorText(t, asAppError(e))))
                }
              >
                {t.contactsClear}
              </button>
            </>
          )}
        </details>
        <div className="setting-row">
          <div>
            <div>{t.eraseTitle}</div>
            <Hint className="hint-plain" text={t.eraseHint} />
          </div>
          <button className="btn btn-danger" onClick={erase}>
            <Icon name="trash" size={16} /> {t.eraseOk}
          </button>
        </div>
      </div>
    </section>
  );
}
