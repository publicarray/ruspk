import { useState } from "react";
import { useNavigate, useSearchParams } from "react-router";
import { post } from "../api";
import AuthCard, { AuthInput } from "../components/auth-card";

export default function ResetPage() {
    const navigate = useNavigate();
    const [params] = useSearchParams();
    const [processing, setProcessing] = useState(false);
    const [error, setError] = useState("");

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
            await post("/reset", { token: params.get("t") ?? "", ...Object.fromEntries(form) });
            navigate("/login", { replace: true });
        } catch {
            setError("Invalid Token or Token has expired!");
            setProcessing(false);
        }
    }

    return (
        <>
            <title>SynoCommunity - Reset</title>
            <AuthCard onSubmit={onSubmit} submitLabel="Set new Password" processing={processing} error={error}>
                <AuthInput label="New Password" type="password" name="password" autoComplete="new-password" />
                <AuthInput
                    label="Confirm Password"
                    type="password"
                    name="password_confirmation"
                    autoComplete="new-password"
                />
            </AuthCard>
        </>
    );
}
