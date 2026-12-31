import { useState } from "react";
import useSWR from "swr";
import { get, post } from "../../api";
import Button from "../../components/button";

export default function ProfilePage() {
    const { data, error, mutate } = useSWR("/api/profile", get);
    const [failure, setFailure] = useState("");
    if (error) return <p className="text-red-500 font-bold p-4">{error.message}</p>;
    if (!data) return <p className="p-4">Loading...</p>;

    async function generate() {
        if (data.api_key && !window.confirm("The current API key will stop working. Continue?")) return;
        setFailure("");
        try {
            await post("/api/profile/api_key", {});
        } catch (e) {
            setFailure(e.message);
        }
        await mutate();
    }

    return (
        <>
            <h1 className="font-semibold text-xl my-4">{data.username}&apos;s Profile</h1>
            <h2 className="font-semibold text-lg">Permissions</h2>
            <ul className="mb-4">
                {data.roles.map((role) => (
                    <li key={role.id}>{role.description}</li>
                ))}
            </ul>
            {data.roles.some((role) => role.name === "developer") && (
                <>
                    <h2 className="font-semibold text-lg">API Key</h2>
                    <p>
                        You have permission to push packages to the repository. Use the following API key to publish
                        packages:
                    </p>
                    <pre className="my-4 overflow-x-auto">
                        <code>{data.api_key ?? "No key generated yet"}</code>
                    </pre>
                    <Button onClick={generate}>Generate API Key</Button>
                    {failure && <p className="text-red-500 font-bold mt-2">{failure}</p>}
                </>
            )}
        </>
    );
}
