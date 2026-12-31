import { useState } from "react";
import useSWR from "swr";
import { get } from "../api";
import { formatCount } from "../format";
import BarChart from "./bar-chart";

const PERIODS = [7, 30, 90];

/** Downloads by DSM version, architecture and package, or of a single package by version */
export default function DownloadCharts({ packageId }) {
    const [days, setDays] = useState(30);
    const query = new URLSearchParams({ days, ...(packageId && { package: packageId }) });
    const { data, error, isValidating } = useSWR(`/api/admin/downloads?${query}`, get, { keepPreviousData: true });
    const versions = data?.packages[0]?.versions.toSorted((a, b) => b.count - a.count).slice(0, 10);

    return (
        <section className="my-6">
            <div className="flex flex-wrap items-center gap-4 mb-4">
                <h2 className="text-xl">Downloads</h2>
                <div role="group" aria-label="Period" className="flex rounded-lg overflow-hidden border dark:border-gray-600">
                    {PERIODS.map((value) => (
                        <button
                            key={value}
                            type="button"
                            aria-pressed={days === value}
                            onClick={() => setDays(value)}
                            className="px-3 py-1.5 bg-white dark:bg-gray-900 aria-pressed:bg-blue-700 aria-pressed:text-white"
                        >
                            {value} days
                        </button>
                    ))}
                </div>
                {data && <span>{formatCount(data.total)} in total</span>}
            </div>
            {error && <p className="text-red-500 font-bold">{error.message}</p>}
            {data && (
                <div
                    className={`grid grid-cols-1 gap-4 lg:grid-cols-2 xl:grid-cols-3 items-start ${isValidating ? "opacity-60" : ""}`}
                >
                    {packageId ? (
                        <BarChart title="Version" rows={versions ?? []} total={data.total} />
                    ) : (
                        <BarChart
                            title="Package"
                            rows={data.packages}
                            split={["Newest version", "Older versions"]}
                            total={data.total}
                        />
                    )}
                    <BarChart title="DSM version" rows={data.firmwares} total={data.total} />
                    <BarChart title="Architecture" rows={data.architectures} total={data.total} />
                </div>
            )}
        </section>
    );
}
