import { useState } from "react";
import { changePassword, post } from "../../api";
import Button from "../../components/button";
import Field from "../../components/field";
import TwoFactor from "../../components/two-factor";
import { useProfile } from "../../profile";

function PasswordForm({ username }) {
    const [error, setError] = useState("");
    const [message, setMessage] = useState("");
    const [busy, setBusy] = useState(false);

    async function onSubmit(event) {
        event.preventDefault();
        const element = event.target;
        const form = new FormData(element);
        setMessage("");
        setError("");
        if (form.get("new_password") !== form.get("confirmation")) {
            setError("The passwords do not match.");
            return;
        }
        setBusy(true);
        try {
            await changePassword(form.get("password"), form.get("new_password"));
            element.reset();
            setMessage("Your password has been changed. Other sessions have ended.");
        } catch (e) {
            setError(e.message);
        }
        setBusy(false);
    }

    return (
        <form onSubmit={onSubmit} className="max-w-sm my-4">
            <h2 className="font-semibold text-lg">Change Password</h2>
            <input type="hidden" name="username" autoComplete="username" value={username} />
            <Field label="Current password" name="password" type="password" autoComplete="current-password" required />
            <Field
                label="New password"
                name="new_password"
                type="password"
                minLength="8"
                autoComplete="new-password"
                required
            />
            <Field label="Confirm new password" name="confirmation" type="password" autoComplete="new-password" required />
            {error && <p className="text-red-500 font-bold mb-2">{error}</p>}
            {message && <p className="font-bold mb-2">{message}</p>}
            <Button type="submit" disabled={busy}>
                Change Password
            </Button>
        </form>
    );
}

export default function ProfilePage() {
    const { profile: data, error, refresh } = useProfile();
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
        await refresh();
    }

    return (
        <>
            <h1 className="font-semibold text-xl my-4">{data.username}&apos;s Profile</h1>
            <h2 className="font-semibold text-lg">Permissions</h2>
            {!data.roles.length && <p>None yet. An administrator can give you access to packages.</p>}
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
            <TwoFactor username={data.username} state={data.two_factor} refresh={refresh} />
            <PasswordForm username={data.username} />
        </>
    );
}
