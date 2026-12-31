import { useSearchParams } from "react-router";

const KEY = "device";

function saved() {
    try {
        return JSON.parse(localStorage.getItem(KEY)) ?? {};
    } catch {
        return {};
    }
}

/**
 * The architecture to show packages for: from the address, or else the one
 * chosen last. `model` is the name of the device if it was chosen by model.
 */
export function useArch() {
    const [params, setParams] = useSearchParams();
    const last = saved();
    const arch = params.get("arch") || last.arch || "";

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
