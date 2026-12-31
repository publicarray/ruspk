import SearchInput from "./search-input";

/** Search field of an admin list */
export default function Search({ list, label }) {
    return (
        <SearchInput
            label={label}
            value={list.param("q")}
            onSearch={(q) => list.set({ q })}
            className="w-full md:w-80"
        />
    );
}
