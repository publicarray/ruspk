import { useEffect, useRef, useState } from "react";

/**
 * A search field that calls `onSearch` once typing pauses. It has its own text,
 * because the address, where `value` comes from, is too slow for fast typing.
 */
export default function SearchInput({ label, value, onSearch, className = "" }) {
    const [text, setText] = useState(value);
    const [sent, setSent] = useState(value);
    const [seen, setSeen] = useState(value);
    const timer = useRef(null);
    // other filters may change while waiting, so call the newest version
    const search = useRef(onSearch);
    useEffect(() => {
        search.current = onSearch;
    });
    useEffect(() => () => clearTimeout(timer.current), []);

    // changed by something else, such as "Clear filters" or going back
    if (value !== seen) {
        setSeen(value);
        if (value !== sent) {
            setSent(value);
            setText(value);
        }
    }

    function change(next) {
        setText(next);
        clearTimeout(timer.current);
        timer.current = setTimeout(() => {
            setSent(next);
            search.current(next);
        }, 250);
    }

    return (
        <input
            type="search"
            aria-label={label}
            placeholder={label}
            value={text}
            onChange={(e) => change(e.target.value)}
            className={`shadow-sm border rounded-sm py-2 px-3 dark:bg-gray-900 dark:border-gray-600 ${className}`}
        />
    );
}
