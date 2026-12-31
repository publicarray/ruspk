/**
 * `columns`: `{ header, cell, sort }`, where `cell` is a function of the row.
 * `nowrap` keeps short values on one line.
 * With `sort` and `onSort`, columns that have a `sort` name can be sorted by.
 * With `selected` (a set of ids) and `onSelect`, rows get a checkbox.
 */
export default function Table({ rows, columns, sort, onSort, selected, onSelect, empty = "Nothing here." }) {
    const allSelected = rows.length > 0 && rows.every((row) => selected?.has(row.id));

    function select(ids, on) {
        const next = new Set(selected);
        ids.forEach((id) => (on ? next.add(id) : next.delete(id)));
        onSelect(next);
    }

    return (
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
                        {columns.map((column) => (
                            <Header key={column.header} column={column} sort={sort} onSort={onSort} />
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
                            {columns.map(({ header, cell, nowrap }) => (
                                <td className={`py-3 px-4 text-left ${nowrap ? "whitespace-nowrap" : ""}`} key={header}>
                                    {cell(row)}
                                </td>
                            ))}
                        </tr>
                    ))}
                </tbody>
            </table>
            {!rows.length && <p className="p-6">{empty}</p>}
        </div>
    );
}

function Header({ column: { header, sort: name }, sort, onSort }) {
    if (!name || !onSort) return <th className="py-3 px-4 text-left">{header}</th>;
    const direction = { [name]: "ascending", [`-${name}`]: "descending" }[sort];
    return (
        <th className="text-left" aria-sort={direction}>
            <button
                type="button"
                className="py-3 px-4 w-full text-left uppercase whitespace-nowrap hover:underline"
                onClick={() => onSort(direction === "descending" ? name : direction ? `-${name}` : name)}
            >
                {header}
                <span aria-hidden="true" className="inline-block w-4 pl-1">
                    {{ ascending: "▲", descending: "▼" }[direction]}
                </span>
            </button>
        </th>
    );
}
