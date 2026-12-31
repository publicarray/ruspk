import { useState } from "react";
import { useSearchParams } from "react-router";
import { logout, post } from "../api";
import AuthCard, { AuthInput, AuthLink } from "../components/auth-card";

export default function ResetPage() {
    const [params] = useSearchParams();
    const [processing, setProcessing] = useState(false);
    const [error, setError] = useState("");
    const [message, setMessage] = useState("");

    async function onSubmit(event) {
        event.preventDefault();
        const form = new FormData(event.target);
        if (form.get("password") !== form.get("password_confirmation")) {
            setError("The passwords do not match.");
            return;
        }
        setProcessing(true);
        setError("");
        try {
            const result = await post("/reset", { token: params.get("t") ?? "", ...Object.fromEntries(form) });
            // a session with the old password has ended
            logout();
            setMessage(result.message);
        } catch (e) {
            setError(e.message);
        }
        setProcessing(false);
    }

    return (
        <>
            <title>SynoCommunity - Reset</title>
            <AuthCard
                onSubmit={message ? undefined : onSubmit}
                submitLabel="Set new Password"
                processing={processing}
                error={error}
                message={message}
                footer={<AuthLink to="/login">Login</AuthLink>}
            >
                {!message && (
                    <>
                        <AuthInput
                            label="New Password"
                            type="password"
                            name="password"
                            minLength="8"
                            autoComplete="new-password"
                        />
                        <AuthInput
                            label="Confirm Password"
                            type="password"
                            name="password_confirmation"
                            autoComplete="new-password"
                        />
                    </>
                )}
            </AuthCard>
        </>
    );
}
