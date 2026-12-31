import { useState } from "react";
import useSWR from "swr";
import { get } from "../api";
import { MODELS_URL } from "../links";

const INPUT = "rounded-lg text-gray-700 dark:bg-gray-900 dark:border-gray-600 dark:text-gray-200";

/** Architectures by model, without the notes in the file */
const loadModels = () =>
    import("../data/syno-models.json").then(({ default: models }) =>
        Object.fromEntries(Object.entries(models).filter(([model]) => !model.startsWith("_"))),
    );

/** Choose a NAS by model or architecture. */
export default function DeviceFilter({ arch, model, choose }) {
    const { data: codes = [] } = useSWR("/api/architectures", get);
    const { data: models = {} } = useSWR("syno-models", loadModels, { revalidateOnFocus: false });
    const [hint, setHint] = useState("");

    function chooseModel(text) {
        const wanted = text.trim().toUpperCase();
        setHint("");
        if (!wanted) {
            if (model) choose("");
            return;
        }
        const found = Object.keys(models).find((name) => name.toUpperCase() === wanted);
        if (!found) setHint(`Unknown model "${text.trim()}". Pick one from the list or choose an architecture.`);
        else if (!codes.includes(models[found])) setHint(`There are no packages for ${found} (${models[found]}).`);
        else choose(models[found], found);
    }

    return (
        <div>
            <div className="flex flex-wrap gap-2">
                <input
                    key={model}
                    list="models"
                    defaultValue={model}
                    placeholder="Your model, e.g. DS920+"
                    aria-label="Model of your NAS"
                    className={INPUT}
                    onChange={(event) => {
                        // chosen from the list
                        if (Object.hasOwn(models, event.target.value)) chooseModel(event.target.value);
                    }}
                    onBlur={(event) => event.target.value !== model && chooseModel(event.target.value)}
                    onKeyDown={(event) => {
                        if (event.key !== "Enter") return;
                        event.preventDefault();
                        chooseModel(event.target.value);
                    }}
                />
                <datalist id="models">
                    {Object.keys(models).map((name) => (
                        <option key={name} value={name} />
                    ))}
                </datalist>
                <select
                    value={arch}
                    aria-label="Architecture"
                    className={INPUT}
                    onChange={(event) => {
                        setHint("");
                        choose(event.target.value);
                    }}
                >
                    <option value="">All architectures</option>
                    {arch && !codes.includes(arch) && <option value={arch}>{arch}</option>}
                    {codes.map((code) => (
                        <option key={code} value={code}>
                            {code}
                        </option>
                    ))}
                </select>
                <a
                    href={MODELS_URL}
                    target="_blank"
                    rel="noreferrer"
                    className="self-center text-sm text-blue-600 dark:text-blue-400 hover:underline"
                >
                    Which architecture is my NAS?
                </a>
            </div>
            {hint && <p className="mt-2 text-red-600 dark:text-red-400">{hint}</p>}
        </div>
    );
}
