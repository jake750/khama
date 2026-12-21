import React from "react";
import ReactDOM from "react-dom/client";
// الخط مضمّن داخل التطبيق (لا اتصال بـ Google Fonts). يدعم العربية واللاتينية.
import "@fontsource/ibm-plex-sans-arabic/400.css";
import "@fontsource/ibm-plex-sans-arabic/500.css";
import "@fontsource/ibm-plex-sans-arabic/600.css";
import "@fontsource/ibm-plex-sans-arabic/700.css";
// R3-V8: خط ثابت العرض للمواصفات والكود الزمني (اللاتينية فقط، وزنان)
import "@fontsource/ibm-plex-mono/latin-400.css";
import "@fontsource/ibm-plex-mono/latin-500.css";
import "./styles.css";
import "./redesign.css";
import "./guide.css";
import "./bubbly.css";
import App from "./App";
import { followSystemMotion } from "./motion";
import { installFocusTrap } from "./focusTrap";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { installGlobalErrorLog } from "./log";
import { installNativeFeel } from "./nativeFeel";

// الأوزان تُطلب قبل أول رسم: وصولها متفرّقةً بعده كان يعيد تخطيط الصفحة كلها مع كل ملف
const sample = document.documentElement.lang === "en" ? "A1" : "خA1";
for (const w of [400, 500, 600, 700]) void document.fonts?.load(`${w} 1em "IBM Plex Sans Arabic"`, sample).catch(() => {});

followSystemMotion();
installFocusTrap();
installGlobalErrorLog();
installNativeFeel();

// في المتصفح فقط (npm run dev): بيانات تجريبية بدل Rust لمعاينة التصميم. لا تدخل في نسخة التطبيق.
const ready = import.meta.env.DEV ? import("./dev-mock") : Promise.resolve();

ready.then(() =>
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <ErrorBoundary>
        <App />
      </ErrorBoundary>
    </React.StrictMode>,
  ),
);
