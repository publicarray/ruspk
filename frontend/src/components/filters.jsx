import SearchInput from "./search-input";

/**
 * One row of filters above an admin list. `filters`: `{ name, label }` for text,
 * and with `options` (`{ value: label }`) a choice.
 */
export default function Filters({ list, filters }) {
    const active = filters.filter(({ name }) => list.param(name));
    return (
        <div className="flex flex-wrap items-center gap-3">
            {filters.map(({ name, label, options }) =>
                options ? (
                    <select
                        key={name}
                        aria-label={label}
                        value={list.param(name)}
                        onChange={(e) => list.set({ [name]: e.target.value })}
                        className="shadow-sm border rounded-sm py-2 pl-3 pr-10 dark:bg-gray-900 dark:border-gray-600"
                    >
                        <option value="">{label}: any</option>
                        {Object.entries(options).map(([value, text]) => (
                            <option key={value} value={value}>
                                {label}: {text}
                            </option>
                        ))}
                    </select>
                ) : (
                    <SearchInput
                        key={name}
                        label={label}
                        value={list.param(name)}
                        onSearch={(text) => list.set({ [name]: text })}
                        className="w-44"
                    />
                ),
            )}
            {active.length > 0 && (
                <button
                    type="button"
                    className="underline"
                    onClick={() => list.set(Object.fromEntries(active.map(({ name }) => [name, ""])))}
                >
                    Clear filters
                </button>
            )}
        </div>
    );
}

export const YES_NO = { true: "yes", false: "no" };
