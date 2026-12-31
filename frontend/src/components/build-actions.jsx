import { useState } from "react";
import { post } from "../api";
import Button from "./button";

const ACTIONS = {
    activate: "Activate",
    deactivate: "Deactivate",
    sign: "Sign",
    unsign: "Remove signature",
    upload: "Move to object storage",
    rehome: "Move back to local storage",
    resync_info: "Resync metadata from file",
    resync_file: "Resync checksum and size",
};

/** Run an action on the selected builds, or on all builds of the selected versions. */
export default function BuildActions({ kind, selected, onDone }) {
    const [action, setAction] = useState("activate");
    const [result, setResult] = useState(null);
    const [busy, setBusy] = useState(false);

    async function run() {
        setBusy(true);
        setResult(null);
        try {
            const outcomes = await post(`/api/build/action/${action}`, { [kind]: [...selected] });
            setResult({
                ok: outcomes.filter((o) => o.status === "ok").length,
                rest: outcomes.filter((o) => o.status !== "ok"),
            });
            onDone();
        } catch (e) {
            setResult({ error: e.message });
        }
        setBusy(false);
    }

    return (
        <div className="mt-4">
            <div className="flex flex-wrap items-center gap-3">
                <select
                    aria-label="Action"
                    value={action}
                    onChange={(e) => setAction(e.target.value)}
                    className="rounded-lg dark:bg-gray-900 dark:border-gray-600"
                >
                    {Object.entries(ACTIONS).map(([value, label]) => (
                        <option key={value} value={value}>
                            {label}
                        </option>
                    ))}
                </select>
                <Button onClick={run} disabled={busy || !selected.size}>
                    {busy ? "Working..." : `Apply to ${selected.size} selected`}
                </Button>
            </div>
            <div role="status" className="mt-2">
                {result?.error && <p className="text-red-500 font-bold">{result.error}</p>}
                {result?.rest && (
                    <p>
                        {result.ok} {result.ok === 1 ? "build" : "builds"} changed.
                    </p>
                )}
                {result?.rest?.map((o) => (
                    <p key={o.build_id} className={o.status === "skipped" ? "" : "text-red-500"}>
                        Build {o.build_id} {o.status}
                        {o.message && `: ${o.message}`}
                    </p>
                ))}
            </div>
        </div>
    );
}
