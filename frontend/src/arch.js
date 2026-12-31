import { useEffect } from "react";
import { useSearchParams } from "react-router";

const KEY = "device";
// Synology's names, as in `arch_from_syno` of the server
const ALIASES = { "88f6281": "88f628x", "88f6282": "88f628x" };

function saved() {
    try {
        return JSON.parse(localStorage.getItem(KEY)) ?? {};
    } catch {
        return {};
    }
}

/** Keep the architecture of a filtered link for the next visit. */
export function rememberArch(arch) {
    if (arch && saved().arch !== arch) localStorage.setItem(KEY, JSON.stringify({ arch, model: "" }));
}

/**
 * The architecture to show packages for: from the address, or else the one
 * chosen last; "all" in the address shows everything and forgets it. `model` is the name of the device if it was chosen by model.
 */
export function useArch() {
    const [params, setParams] = useSearchParams();
    const last = saved();
    const wanted = params.get("arch") || last.arch || "";
    const arch = wanted === "all" ? "" : (ALIASES[wanted] ?? wanted);

    useEffect(() => {
        if (wanted === "all") localStorage.removeItem(KEY);
    }, [wanted]);

    function choose(arch, model = "") {
        if (arch) localStorage.setItem(KEY, JSON.stringify({ arch, model }));
        else localStorage.removeItem(KEY);
        setParams((params) => {
            if (arch) params.set("arch", arch);
            else params.delete("arch");
            params.delete("page");
            return params;
        });
    }
    return { arch, model: last.arch === arch ? last.model : "", choose };
}
