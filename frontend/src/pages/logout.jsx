import { useEffect } from "react";
import { logout } from "../api";

export default function LogoutPage() {
    useEffect(logout, []);
    return (
        <main className="text-gray-700 dark:text-gray-300 p-6">
            <title>SynoCommunity - Logout</title>
            <p>You are now logged out!</p>
        </main>
    );
}
