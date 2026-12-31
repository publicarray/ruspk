import { useState } from "react";
import useSWR from "swr";
import { get } from "../api";
import Button from "./button";

const PAGE_SIZE = 15;

/** One page of an admin list. */
export function useList(resource) {
    const [page, setPage] = useState(1);
    const [search, setSearchText] = useState("");
    const query = new URLSearchParams({ page, size: PAGE_SIZE, ...(search && { q: search }) });
    const { data, error, isLoading, mutate } = useSWR(`/api/${resource}?${query}`, get, { keepPreviousData: true });
    const [failure, setFailure] = useState("");

    function setSearch(text) {
        setSearchText(text);
        setPage(1);
    }

    /** Run a change, show why it failed if it does, and reload the list. */
    async function change(action) {
        setFailure("");
        try {
            await action();
        } catch (e) {
            setFailure(e.message);
        }
        await mutate();
    }
    return {
        rows: data ?? [],
        error: failure || error?.message,
        isLoading,
        page,
        setPage,
        search,
        setSearch,
        change,
        refresh: mutate,
    };
}

/**
 * `columns`: `{ header, cell }`, where `cell` is a function of the row.
 * With `selected` (a set of ids) and `onSelect`, rows get a checkbox.
 */
export default function DataTable({ list, columns, selected, onSelect }) {
    const { rows, error, isLoading, page, setPage } = list;
    const allSelected = rows.length > 0 && rows.every((row) => selected?.has(row.id));

    function select(ids, on) {
        const next = new Set(selected);
        ids.forEach((id) => (on ? next.add(id) : next.delete(id)));
        onSelect(next);
    }

    return (
        <>
            {error && <p className="text-red-500 font-bold mt-4">{error}</p>}
            <div className="overflow-x-auto bg-white dark:bg-gray-900 shadow-md rounded-sm my-6">
                <table className="w-full table-auto">
                    <thead>
                        <tr className="bg-gray-200 text-black dark:bg-black dark:text-gray-300 uppercase text-sm leading-normal">
                            {selected && (
                                <th className="pl-4">
                                    <input
                                        type="checkbox"
                                        aria-label="Select all"
                                        checked={allSelected}
                                        onChange={(e) => select(rows.map((row) => row.id), e.target.checked)}
                                    />
                                </th>
                            )}
                            {columns.map(({ header }) => (
                                <th className="py-3 px-4 text-left" key={header}>
                                    {header}
                                </th>
                            ))}
                        </tr>
                    </thead>
                    <tbody className="text-gray-700 dark:text-gray-300 text-sm">
                        {rows.map((row) => (
                            <tr
                                className="border-b hover:bg-gray-100 dark:border-gray-600 dark:hover:bg-gray-800"
                                key={row.id}
                            >
                                {selected && (
                                    <td className="pl-4">
                                        <input
                                            type="checkbox"
                                            aria-label={`Select ${row.id}`}
                                            checked={selected.has(row.id)}
                                            onChange={(e) => select([row.id], e.target.checked)}
                                        />
                                    </td>
                                )}
                                {columns.map(({ header, cell }) => (
                                    <td className="py-3 px-4 text-left" key={header}>
                                        {cell(row)}
                                    </td>
                                ))}
                            </tr>
                        ))}
                    </tbody>
                </table>
                {!rows.length && !error && <p className="p-6">{isLoading ? "Loading..." : "Nothing here."}</p>}
            </div>
            <div className="flex mb-4">
                <Button className="mr-auto" disabled={page <= 1} onClick={() => setPage(page - 1)}>
                    Previous
                </Button>
                <Button className="ml-auto" disabled={rows.length < PAGE_SIZE} onClick={() => setPage(page + 1)}>
                    Next
                </Button>
            </div>
        </>
    );
}
