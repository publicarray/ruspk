import useSWR from "swr";
import { get } from "./api";

/** The current user and what they may do. The server checks it again. */
export function useProfile() {
    const { data: profile, error, mutate } = useSWR("/api/profile", get);
    const has = (...names) => profile?.roles.some((role) => names.includes(role.name)) ?? false;
    return {
        profile,
        error,
        refresh: mutate,
        isAdmin: has("admin"),
        managesPackages: has("admin", "package_admin"),
        publishes: has("admin", "package_admin", "developer"),
    };
}
