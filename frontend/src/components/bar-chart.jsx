import { useState } from "react";
import { formatCount } from "../format";

const MAIN = "bg-[#257de0] dark:bg-[#338ced]";
const REST = "bg-gray-400 dark:bg-gray-500";

/**
 * Ranked bars with a table of the same numbers. Rows: `{ label, count }`. With
 * `split` (`[name of "latest", name of the rest]`) a bar shows how much of its
 * count is `latest`, and `versions` in the tooltip.
 */
export default function BarChart({ title, rows, split, total }) {
    const [current, setCurrent] = useState(null);
    const max = Math.max(...rows.map((row) => row.count), 1);
    const share = (count) => (total ? `${((count / total) * 100).toFixed(1)}%` : "");

    return (
        <section className="bg-white dark:bg-gray-900 shadow-md rounded-sm p-4">
            <h3 className="font-bold">{title}</h3>
            {split && rows.length > 0 && (
                <ul className="flex gap-4 mt-1 text-sm text-gray-600 dark:text-gray-400">
                    {split.map((name, i) => (
                        <li key={name}>
                            <span className={`inline-block size-3 rounded-xs mr-1.5 ${i ? REST : MAIN}`} />
                            {name}
                        </li>
                    ))}
                </ul>
            )}
            {!rows.length && <p className="mt-3">No downloads in this period.</p>}
            <ul className="mt-3">
                {rows.map((row) => {
                    const latest = split ? row.latest : row.count;
                    const width = (count) => ({ width: `${(count / max) * 100}%` });
                    return (
                        <li
                            key={row.label}
                            tabIndex={0}
                            onPointerEnter={() => setCurrent(row.label)}
                            onPointerLeave={() => setCurrent(null)}
                            onFocus={() => setCurrent(row.label)}
                            onBlur={() => setCurrent(null)}
                            className="group relative grid grid-cols-[7.5rem_1fr] items-center gap-3 py-1 text-sm rounded-sm hover:bg-gray-100 dark:hover:bg-gray-800"
                        >
                            <span className="wrap-anywhere leading-tight">{row.label}</span>
                            {/* room for the number after the longest bar */}
                            <span className="flex items-center pr-20">
                                <span className="flex w-full items-center">
                                    {latest > 0 && (
                                        <span
                                            style={width(latest)}
                                            className={`h-4 min-w-0.5 shrink-0 ${MAIN} ${latest === row.count ? "rounded-r-sm" : ""}`}
                                        />
                                    )}
                                    {row.count > latest && (
                                        <span
                                            style={width(row.count - latest)}
                                            className={`h-4 min-w-0.5 shrink-0 rounded-r-sm ${REST} ${latest > 0 ? "border-l-2 border-white dark:border-gray-900" : ""}`}
                                        />
                                    )}
                                    <span className="pl-2 tabular-nums">{formatCount(row.count)}</span>
                                </span>
                            </span>
                            {current === row.label && <Tooltip row={row} split={split} share={share(row.count)} />}
                        </li>
                    );
                })}
            </ul>
            {rows.length > 0 && (
                <details className="mt-3 text-sm">
                    <summary className="cursor-pointer">Show as table</summary>
                    <div className="max-h-80 overflow-auto mt-2">
                        <table className="w-full">
                            <tbody>
                                {rows.map((row) => (
                                    <Rows key={row.label} row={row} share={share(row.count)} />
                                ))}
                            </tbody>
                        </table>
                    </div>
                </details>
            )}
        </section>
    );
}

function Rows({ row, share }) {
    return (
        <>
            <tr className="border-b dark:border-gray-700">
                <th className="text-left py-1 font-medium">{row.label}</th>
                <td className="text-right tabular-nums">{formatCount(row.count)}</td>
                <td className="text-right tabular-nums w-16">{share}</td>
            </tr>
            {row.versions?.map((version) => (
                <tr key={version.label} className="text-gray-600 dark:text-gray-400">
                    <th className="text-left pl-4 font-normal">{version.label}</th>
                    <td className="text-right tabular-nums">{formatCount(version.count)}</td>
                    <td />
                </tr>
            ))}
        </>
    );
}

const SHOWN = 6;

function Tooltip({ row, split, share }) {
    const rest = row.versions?.slice(SHOWN) ?? [];
    return (
        <div
            role="tooltip"
            className="absolute z-10 left-32 top-full pointer-events-none rounded-md border bg-white dark:bg-gray-800 dark:border-gray-600 shadow-lg p-3 min-w-44"
        >
            <p>
                <strong>{formatCount(row.count)}</strong> {row.label}
            </p>
            {share && <p className="text-gray-600 dark:text-gray-400">{share} of all downloads</p>}
            {split && (
                <p className="text-gray-600 dark:text-gray-400">
                    {Math.round((row.latest / row.count) * 100)}% newest version
                </p>
            )}
            {row.versions?.slice(0, SHOWN).map((version) => (
                <p key={version.label} className="flex justify-between gap-4">
                    <span>{version.label}</span>
                    <strong className="tabular-nums">{formatCount(version.count)}</strong>
                </p>
            ))}
            {rest.length > 0 && (
                <p className="flex justify-between gap-4">
                    <span>{rest.length} more</span>
                    <strong className="tabular-nums">
                        {formatCount(rest.reduce((sum, version) => sum + version.count, 0))}
                    </strong>
                </p>
            )}
        </div>
    );
}
