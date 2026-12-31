import { Link } from "react-router";
import ThemeChanger from "./theme-changer";

const NAV_LINK =
    "leading-loose md:h-12 px-2 sm:px-4 xl:px-3 py-2 rounded-lg transition-all hover:bg-gray-200 dark:hover:bg-gray-700";

export function NavLink({ to, children }) {
    return (
        <Link
            to={to}
            className={NAV_LINK}
        >
            {children}
        </Link>
    );
}

/** A link to another site that looks like the others */
export function NavExternal({ href, children }) {
    return (
        <a href={href} className={NAV_LINK}>
            {children}
        </a>
    );
}

export default function Nav({ home, suffix, children }) {
    return (
        <nav className="bg-gray-100 dark:bg-gray-900 flex flex-wrap md:flex-row justify-between md:items-center md:space-x-2 py-6 px-6 relative">
            <Link to={home} className="block text-gray-500 dark:text-gray-200 text-xl lg:text-2xl font-bold">
                <span className="text-blue-600 dark:text-blue-400">Syno</span>Community{suffix}
            </Link>
            <div className="flex md:flex-row flex-wrap text-gray-700 dark:text-gray-300">
                {children}
                <ThemeChanger />
            </div>
        </nav>
    );
}
