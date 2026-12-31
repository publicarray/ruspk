/** Search field of an admin list */
export default function Search({ list, label }) {
    return (
        <input
            type="search"
            aria-label={label}
            placeholder={label}
            value={list.search}
            onChange={(e) => list.setSearch(e.target.value)}
            className="shadow-sm border rounded-sm py-2 px-3 w-full md:w-80 dark:bg-gray-900 dark:border-gray-600"
        />
    );
}
