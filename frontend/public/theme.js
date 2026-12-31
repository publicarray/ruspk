// Loaded before the first paint, so that dark mode does not flash.
// A file of its own because the content security policy forbids inline scripts.
{
    const theme = localStorage.getItem("theme");
    const dark = theme === "dark" || (theme !== "light" && matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.classList.toggle("dark", dark);
}
