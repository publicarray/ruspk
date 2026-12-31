import { Outlet } from "react-router";
import Nav, { NavExternal, NavLink } from "./nav";
import { isLoggedIn } from "../api";
import { DOCS_URL } from "../links";

function FooterLink({ href, children }) {
    return (
        <a
            className="text-blue-500 dark:text-blue-400 hover:text-blue-700 dark:hover:text-blue-500 hover:underline"
            href={href}
        >
            {children}
        </a>
    );
}

export default function Layout() {
    return (
        <>
            <div className="flex min-h-screen flex-col w-full dark:bg-gray-800 dark:text-white">
                <Nav home="/">
                    <NavLink to="/">Home</NavLink>
                    <NavLink to="/packages">Packages</NavLink>
                    <NavExternal href={DOCS_URL}>Docs</NavExternal>
                    {isLoggedIn() ? <NavLink to="/admin">Admin</NavLink> : <NavLink to="/login">Login</NavLink>}
                </Nav>
                <div>
                    <Outlet />
                </div>
            </div>
            <footer className="border-t dark:bg-gray-800 dark:border-gray-600">
                <div className="text-center text-gray-700 dark:text-gray-300 text-sm p-10">
                    <p>Re-Implementation by Sebastian Schmidt.</p>
                    <p>Designed by Antoine Bertin.</p>
                    <p>
                        Maintained by{" "}
                        <FooterLink href="https://github.com/orgs/SynoCommunity/people">SynoCommunity</FooterLink> with
                        the help of{" "}
                        <FooterLink href="https://github.com/SynoCommunity/spksrc/graphs/contributors">
                            contributors
                        </FooterLink>
                        .
                    </p>
                    <p>
                        Code licensed under{" "}
                        <FooterLink href="https://github.com/SynoCommunity/spkrepo/blob/master/LICENSE">MIT</FooterLink>
                        .
                    </p>
                </div>
            </footer>
        </>
    );
}
