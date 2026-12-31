import { Link, useParams, useSearchParams } from "react-router";
import useSWR from "swr";
import { get } from "../api";
import NotFoundPage from "../pages/not-found";

/** An entry of an admin list with `{ data, error, refresh, query }` */
export function useDetails(kind) {
    const { id } = useParams();
    const [params] = useSearchParams();
    const query = params.size ? `?${params}` : "";
    const { data, error, mutate } = useSWR(`/api/admin/${kind}/${id}${query}`, get);
    return { kind, data, error, refresh: mutate, query };
}

/** Title, links to the list and to the neighbours in it. `children` gets the data. */
export function DetailsPage({ entry: { kind, data, error, query }, title, children }) {
    if (error?.status === 404) return <NotFoundPage />;
    if (error) return <p className="text-red-500 font-bold my-4">{error.message}</p>;
    if (!data) return <p className="my-4">Loading...</p>;
    return (
        <>
            <div className="flex flex-wrap items-center gap-x-6 gap-y-2 my-4">
                <h1 className="text-2xl mr-auto">{title(data)}</h1>
                <nav aria-label="Entries" className="flex gap-6">
                    <Step to={data.previous && `/admin/${kind}/${data.previous}${query}`}>← Previous</Step>
                    <DetailsLink to={`/admin/${kind}${query}`}>All {kind}s</DetailsLink>
                    <Step to={data.next && `/admin/${kind}/${data.next}${query}`}>Next →</Step>
                </nav>
            </div>
            {children(data)}
        </>
    );
}

function Step({ to, children }) {
    if (!to) return <span className="text-gray-500">{children}</span>;
    return <DetailsLink to={to}>{children}</DetailsLink>;
}

export function DetailsLink(props) {
    return <Link className="text-blue-700 dark:text-blue-400 hover:underline" {...props} />;
}

/** `items`: `{ label: value }`. Empty values are shown as "-". */
export function Section({ title, items }) {
    return (
        <section className="bg-white dark:bg-gray-900 shadow-md rounded-sm p-4 min-w-0">
            <h2 className="font-bold mb-2">{title}</h2>
            <dl className="grid grid-cols-1 sm:grid-cols-[10rem_1fr] gap-x-4 sm:gap-y-1 text-sm">
                {Object.entries(items).map(([label, value]) => (
                    <div key={label} className="contents">
                        <dt className="text-gray-600 dark:text-gray-400 max-sm:mt-2">{label}</dt>
                        <dd className="wrap-anywhere whitespace-pre-line min-w-0">{value || value === 0 ? value : "-"}</dd>
                    </div>
                ))}
            </dl>
        </section>
    );
}

export function Sections({ children }) {
    return <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 items-start">{children}</div>;
}

/** Somebody or something with an optional address, which comes from the package */
export function External({ name, url }) {
    if (!/^https?:\/\//i.test(url ?? "")) return name || url || "-";
    return (
        <a className="text-blue-700 dark:text-blue-400 hover:underline" href={url} rel="noreferrer noopener" target="_blank">
            {name || url}
        </a>
    );
}

/** A long text that starts folded */
export function LongText({ text }) {
    if (!text || text.length <= 250) return text || "-";
    return (
        <details>
            <summary className="cursor-pointer">{text.slice(0, 250)}…</summary>
            <div className="mt-2 max-h-96 overflow-auto">{text}</div>
        </details>
    );
}
