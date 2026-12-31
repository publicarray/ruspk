import { useState } from "react";
import { useSearchParams } from "react-router";
import { post } from "../api";
import AuthCard, { AuthInput, AuthLink } from "../components/auth-card";

/** Confirms the address with the token of the link in the mail, or without one sends a new link. */
export default function ConfirmPage() {
    const [params] = useSearchParams();
    const [expired, setExpired] = useState(false);
    const [processing, setProcessing] = useState(false);
    const [error, setError] = useState("");
    const [message, setMessage] = useState("");
    const token = expired ? null : params.get("t");

    async function onSubmit(event) {
        event.preventDefault();
        const email = new FormData(event.target).get("email");
        setProcessing(true);
        setError("");
        try {
            // needs a click, because mail scanners open links
            const result = token ? await post("/confirm", { token }) : await post("/newconfirm", { email });
            setMessage(result.message);
        } catch (e) {
            setError(e.message);
            if (token && e.status === 422) setExpired(true);
        }
        setProcessing(false);
    }

    return (
        <>
            <title>SynoCommunity - Confirm e-mail address</title>
            <AuthCard
                onSubmit={message ? undefined : onSubmit}
                submitLabel={token ? "Confirm e-mail address" : "Send a new link"}
                processing={processing}
                error={error}
                message={message}
                footer={<AuthLink to="/login">Login</AuthLink>}
            >
                {!token && !message && <AuthInput label="E-mail" type="email" name="email" autoComplete="email" />}
            </AuthCard>
        </>
    );
}
