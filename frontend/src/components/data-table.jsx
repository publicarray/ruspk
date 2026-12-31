import { useState } from "react";
import { useSearchParams } from "react-router";
import useSWR from "swr";
import { get } from "../api";
import Button from "./button";
import Table from "./table";

const PAGE_SIZE = 15;

/**
 * One page of an admin list. Page, order and filters are kept in the address,
 * so that they are still there when coming back from an entry.
 */
export function useList(resource, defaultSort) {
    const [params, setParams] = useSearchParams();
    const page = Math.max(1, Number(params.get("page")) || 1);
    const query = new URLSearchParams(params);
    query.set("page", page);
    query.set("size", PAGE_SIZE);
    const { data, error, isLoading, mutate } = useSWR(`/api/${resource}?${query}`, get, { keepPreviousData: true });
    const [failure, setFailure] = useState("");

    /** Set parameters, or remove those without a value, and go to the first page. */
    function set(values) {
        setParams(
            (old) => {
                const next = new URLSearchParams(old);
                next.delete("page");
                for (const [name, value] of Object.entries(values)) {
                    if (value) next.set(name, value);
                    else next.delete(name);
                }
                return next;
            },
            { replace: true },
        );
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
        setPage: (value) => set({ page: value > 1 && value }),
        sort: params.get("sort") ?? defaultSort,
        param: (name) => params.get(name) ?? "",
        set,
        /** Address of an entry that remembers the list */
        link: (path) => `${path}${params.size ? `?${params}` : ""}`,
        change,
        refresh: mutate,
    };
}

/** See `Table` for `columns`, `selected` and `onSelect`. */
export default function DataTable({ list, columns, selected, onSelect }) {
    const { rows, error, isLoading, page, setPage } = list;
    return (
        <>
            {error && <p className="text-red-500 font-bold mt-4">{error}</p>}
            <Table
                rows={rows}
                columns={columns}
                sort={list.sort}
                onSort={(sort) => list.set({ sort })}
                selected={selected}
                onSelect={onSelect}
                empty={isLoading ? "Loading..." : error ? "" : "Nothing here."}
            />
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
