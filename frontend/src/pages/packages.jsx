import { Link, useSearchParams } from "react-router";
import useSWR from "swr";
import { get } from "../api";
import { rememberArch, useArch } from "../arch";
import { ArchivedBadge, DownloadsBadge } from "../components/badges";
import Button from "../components/button";
import DeviceFilter from "../components/device-filter";
import { PackageIcon } from "../components/image";

// the most the server returns at once
const PAGE_SIZE = 100;

function Cards({ rows, arch }) {
    return (
        <div className="grid grid-cols-1 gap-3 px-4 sm:grid-cols-2 lg:grid-cols-3 2xl:grid-cols-4">
            {rows.map((row) => (
                <Link
                    key={row.name}
                    to={{ pathname: `/package/${encodeURIComponent(row.name)}`, search: arch && `arch=${arch}` }}
                    className={`flex gap-4 p-3 rounded-lg text-black bg-gray-100 hover:bg-gray-200 dark:text-gray-300 dark:bg-gray-900 dark:hover:bg-gray-700 ${row.archived ? "opacity-60 grayscale-60" : ""}`}
                >
                    <PackageIcon
                        className="size-16 shrink-0 rounded-lg object-contain"
                        width="64"
                        height="64"
                        name={row.name}
                        revision={row.revision}
                    />
                    <div className="min-w-0 flex-1">
                        <h3 className="text-lg font-semibold leading-tight truncate">{row.displayname ?? row.name}</h3>
                        <p className="flex flex-wrap items-center gap-x-2 text-sm text-gray-500 dark:text-gray-400">
                            v{row.version}-{row.revision}
                            {row.archived ? <ArchivedBadge /> : <DownloadsBadge count={row.recent_download_count} />}
                        </p>
                        <p className="mt-1 text-sm line-clamp-2">{row.description}</p>
                    </div>
                </Link>
            ))}
        </div>
    );
}

export default function PackagesPage() {
    const [params, setParams] = useSearchParams();
    const { arch, model, choose } = useArch();
    const page = Math.max(1, Number(params.get("page")) || 1);
    const search = params.get("q") ?? "";
    const { data, error } = useSWR(
        `/api/package?${new URLSearchParams({ page, size: PAGE_SIZE, q: search, ...(arch && { arch }) })}`,
        get,
        { keepPreviousData: true, onSuccess: () => rememberArch(arch) },
    );
    const show = (page, q) => {
        setParams({ ...(arch && { arch }), ...(q && { q }), ...(page > 1 && { page }) });
        window.scrollTo(0, 0);
    };
    const active = data?.filter((row) => !row.archived) ?? [];
    const archived = data?.filter((row) => row.archived) ?? [];

    return (
        <main className="max-w-screen-2xl mx-auto">
            <title>SynoCommunity - Packages</title>
            <h1 className="sr-only">Packages</h1>
            <div className="p-4 flex flex-wrap gap-2">
                <form
                    key={search}
                    role="search"
                    className="w-full max-w-md"
                    onSubmit={(event) => {
                        event.preventDefault();
                        show(1, new FormData(event.target).get("q").trim());
                    }}
                >
                    <input
                        type="search"
                        name="q"
                        defaultValue={search}
                        placeholder="Search packages"
                        aria-label="Search packages"
                        className="w-full rounded-lg text-gray-700 dark:bg-gray-900 dark:border-gray-600 dark:text-gray-200"
                    />
                </form>
                <DeviceFilter arch={arch} model={model} choose={choose} />
            </div>
            {arch && (
                <p className="px-4 pb-2">
                    Showing packages for <strong>{model ? `${model} (${arch})` : arch}</strong>.{" "}
                    <button
                        type="button"
                        className="text-blue-600 dark:text-blue-400 hover:underline"
                        onClick={() => choose("")}
                    >
                        Show all
                    </button>
                </p>
            )}
            {error && (
                <p className="text-red-500 font-bold p-4">
                    {error.status === 404 ? `Unknown architecture "${arch}".` : error.message}
                </p>
            )}
            {!data && !error && <p className="p-4">Loading...</p>}
            {!error && data?.length === 0 && <p className="p-4">No packages found.</p>}
            {!error && <Cards rows={active} arch={arch} />}
            {!error && archived.length > 0 && (
                <section>
                    <h2 className="text-2xl mx-4 mt-8">Archived Packages</h2>
                    <p className="mx-4 mb-2 text-gray-500 dark:text-gray-400">
                        These packages are no longer offered to devices and are not actively maintained.
                    </p>
                    <Cards rows={archived} arch={arch} />
                </section>
            )}
            {(page > 1 || data?.length === PAGE_SIZE) && (
                <div className="flex items-center m-4">
                    <Button className="mr-auto" disabled={page <= 1} onClick={() => show(page - 1, search)}>
                        Previous
                    </Button>
                    <span>Page {page}</span>
                    <Button
                        className="ml-auto"
                        disabled={!data || data.length < PAGE_SIZE}
                        onClick={() => show(page + 1, search)}
                    >
                        Next
                    </Button>
                </div>
            )}
        </main>
    );
}
