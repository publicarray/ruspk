import { useSyncExternalStore } from "react";

const listeners = new Set();
const isDark = () => document.documentElement.classList.contains("dark");

function apply(dark) {
    document.documentElement.classList.toggle("dark", dark);
    listeners.forEach((notify) => notify());
}

// follow the system until a theme is chosen
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", (event) => {
    if (!localStorage.getItem("theme")) apply(event.matches);
});

function subscribe(notify) {
    listeners.add(notify);
    return () => listeners.delete(notify);
}

export function useTheme() {
    const dark = useSyncExternalStore(subscribe, isDark);
    const toggle = () => {
        localStorage.setItem("theme", dark ? "light" : "dark");
        apply(!dark);
    };
    return { dark, toggle };
}
