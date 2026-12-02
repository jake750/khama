import { memo, useInsertionEffect, useState, type ComponentType } from "react";

/* eslint-disable-next-line @typescript-eslint/no-explicit-any */
type Fn = (...args: any[]) => unknown;

/**
 * دوال بهوية ثابتة تستدعي دائمًا أحدث نسخة. App يُعاد رسمه مع كل تقدّم وتنبيه ويعيد إنشاء دواله،
 * وهوية جديدة لكل دالة تُبطل memo تحتها. للأفعال وحدها (ضغطة، أثر، رد متأخر):
 * دالة تُستدعى أثناء الرسم نفسه قد ترى النسخة السابقة، فلا تمر من هنا.
 */
export function createStable() {
  let latest: Record<string, unknown> = {};
  const wrappers = new Map<string, Fn>();
  return {
    set(impl: object) {
      latest = impl as Record<string, unknown>;
    },
    wrap(name: string): Fn {
      let fn = wrappers.get(name);
      if (!fn) {
        fn = (...args) => (latest[name] as Fn | undefined)?.(...args);
        wrappers.set(name, fn);
      }
      return fn;
    },
  };
}

/** كائن أفعال ثابت الهوية هو ودواله */
export function useActions<T extends object>(impl: T): T {
  const [stable] = useState(createStable);
  // قبل آثار الأبناء في الرسم نفسه، فلا يستدعي أثرٌ نسخة قديمة
  useInsertionEffect(() => stable.set(impl));
  const [actions] = useState(() => Object.fromEntries(Object.keys(impl).map((k) => [k, stable.wrap(k)])) as T);
  return actions;
}

/**
 * memo لشاشة تُمرَّر لها دوال جديدة مع كل رسم لـ App: تُثبَّت هوية كل دالة، فلا يُعاد رسم الشاشة إلا إن تغيّرت بياناتها.
 * ما كان undefined (فعل غير متاح على الهاتف مثلًا) يبقى undefined.
 */
export function memoView<P extends object>(View: ComponentType<P>) {
  const Memo = memo(View) as unknown as ComponentType<P>;
  function StableView(props: P) {
    const [stable] = useState(createStable);
    useInsertionEffect(() => stable.set(props));
    const fixed = Object.fromEntries(Object.entries(props).map(([k, v]) => [k, typeof v === "function" ? stable.wrap(k) : v]));
    return <Memo {...(fixed as P)} />;
  }
  StableView.displayName = `memoView(${View.displayName || View.name})`;
  return StableView;
}
