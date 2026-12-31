import { Navigate, Outlet } from "react-router";
import Nav, { NavLink } from "./nav";
import { isLoggedIn } from "../api";
import { useProfile } from "../profile";

export default function AdminLayout() {
    if (!isLoggedIn()) return <Navigate to="/login" replace />;
    return <Admin />;
}

function Admin() {
    const { isAdmin, managesPackages, publishes } = useProfile();
    return (
        <div className="flex min-h-screen flex-col w-full dark:bg-gray-800 dark:text-white">
            <title>SynoCommunity - Admin</title>
            <Nav home="/admin" suffix=" - Admin">
                <NavLink to="/">Home</NavLink>
                {isAdmin && <NavLink to="/admin/user">User</NavLink>}
                {managesPackages && (
                    <>
                        <NavLink to="/admin/architecture">Architecture</NavLink>
                        <NavLink to="/admin/firmware">Firmware</NavLink>
                        <NavLink to="/admin/service">Service</NavLink>
                        <NavLink to="/admin/screenshot">Screenshot</NavLink>
                        <NavLink to="/admin/package">Package</NavLink>
                    </>
                )}
                {publishes && (
                    <>
                        <NavLink to="/admin/version">Version</NavLink>
                        <NavLink to="/admin/build">Build</NavLink>
                    </>
                )}
                <NavLink to="/admin/profile">Profile</NavLink>
                <NavLink to="/logout">Logout</NavLink>
            </Nav>
            <main className="container mx-auto px-2">
                <Outlet />
            </main>
        </div>
    );
}
