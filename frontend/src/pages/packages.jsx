import { Link, useSearchParams } from "react-router";
import useSWR from "swr";
import { get } from "../api";
import Button from "../components/button";
import { PackageIcon } from "../components/image";

const PAGE_SIZE = 60;

export default function PackagesPage() {
    const [params, setParams] = useSearchParams();
    const page = Math.max(1, Number(params.get("page")) || 1);
    const search = params.get("q") ?? "";
    const { data, error } = useSWR(
        `/api/package?${new URLSearchParams({ page, size: PAGE_SIZE, q: search })}`,
        get,
        { keepPreviousData: true },
    );
    const show = (page, q) => {
        setParams({ ...(q && { q }), ...(page > 1 && { page }) });
        window.scrollTo(0, 0);
    };

    return (
        <main>
            <title>SynoCommunity - Packages</title>
            <form
                key={search}
                role="search"
                className="p-4"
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
                    className="w-full max-w-md rounded-lg text-gray-700 dark:bg-gray-900 dark:border-gray-600 dark:text-gray-200"
                />
            </form>
            {error && <p className="text-red-500 font-bold p-4">{error.message}</p>}
            {!data && !error && <p className="p-4">Loading...</p>}
            {data?.length === 0 && <p className="p-4">No packages found.</p>}
            <div className="flex flex-wrap overflow-x-hidden">
                {data?.map((row) => (
                    <Link
                        key={row.name}
                        to={`/package/${encodeURIComponent(row.name)}`}
                        className="text-black bg-gray-100 hover:bg-gray-200 dark:text-gray-300 dark:bg-gray-900 dark:hover:bg-gray-700 p-4 m-2 flex-auto rounded-md md:w-72"
                    >
                        <h2 className="text-2xl text-center mb-2">{row.displayname ?? row.name}</h2>
                        <PackageIcon
                            className="rounded-xl mb-2 mx-auto"
                            name={row.name}
                            revision={row.revision}
                            title={row.name}
                        />
                        <p className="text-center text-gray-500 dark:text-gray-400 text-sm">
                            v{row.version}-{row.revision}
                        </p>
                    </Link>
                ))}
            </div>
            <div className="flex m-4">
                <Button className="mr-auto" disabled={page <= 1} onClick={() => show(page - 1, search)}>
                    Previous
                </Button>
                <Button
                    className="ml-auto"
                    disabled={!data || data.length < PAGE_SIZE}
                    onClick={() => show(page + 1, search)}
                >
                    Next
                </Button>
            </div>
        </main>
    );
}
