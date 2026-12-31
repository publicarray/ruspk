import { useState } from "react";
import { useNavigate } from "react-router";
import useSWR, { useSWRConfig } from "swr";
import { get, login, post } from "../api";
import AuthCard, { AUTH_LINK, AuthInput, AuthLink } from "../components/auth-card";
import Field from "../components/field";
import Modal from "../components/modal";

export default function LoginPage() {
    const navigate = useNavigate();
    const { mutate } = useSWRConfig();
    const { data: settings } = useSWR("/api/settings", get);
    const [processing, setProcessing] = useState(false);
    const [error, setError] = useState("");
    const [message, setMessage] = useState("");
    const [isOpen, setIsOpen] = useState(false);
    // e-mail and password, while asking for the code
    const [credentials, setCredentials] = useState(null);

    async function onSubmit(event) {
        event.preventDefault();
        const form = new FormData(event.target);
        const { email, password } = credentials ?? Object.fromEntries(form);
        setProcessing(true);
        setError("");
        try {
            await login(email, password, form.get("code") ?? undefined);
            // forget what the previous user could see
            await mutate(() => true, undefined, { revalidate: false });
            navigate("/admin", { replace: true });
        } catch (e) {
            if (e.message === "two_factor_required") setCredentials({ email, password });
            else if (e.message === "two_factor_invalid") setError("This code is not valid. Every code works only once.");
            else setError(e.status === 401 ? "Invalid Credentials" : e.message);
            setProcessing(false);
        }
    }

    async function resetPassword(form) {
        setMessage((await post("/newreset", { email: form.get("email") })).message);
    }

    return (
        <>
            <title>SynoCommunity - Login</title>
            <AuthCard
                onSubmit={onSubmit}
                submitLabel="Login"
                processing={processing}
                error={error}
                message={message}
                footer={
                    credentials ? (
                        <button
                            type="button"
                            className={AUTH_LINK}
                            onClick={() => {
                                setCredentials(null);
                                setError("");
                            }}
                        >
                            Use another account
                        </button>
                    ) : settings?.mail && (
                        <>
                            <button type="button" onClick={() => setIsOpen(true)} className={AUTH_LINK}>
                                Forgot Password
                            </button>
                            {settings.registration && <AuthLink to="/register">Register</AuthLink>}
                            <AuthLink to="/confirm">Resend confirmation</AuthLink>
                        </>
                    )
                }
            >
                {credentials ? (
                    <>
                        <AuthInput
                            key="code"
                            label="Code from your authenticator app"
                            name="code"
                            autoComplete="one-time-code"
                            autoFocus
                        />
                        <p className="mb-5 text-sm">No access to the app? Enter one of your recovery codes.</p>
                    </>
                ) : (
                    <>
                        <AuthInput label="E-mail" type="email" name="email" autoComplete="username" />
                        <AuthInput label="Password" type="password" name="password" autoComplete="current-password" />
                    </>
                )}
            </AuthCard>
            <Modal
                isOpen={isOpen}
                onClose={() => setIsOpen(false)}
                title="Reset Password"
                submitLabel="Reset"
                onSubmit={resetPassword}
            >
                <Field data-autofocus label="E-mail" name="email" type="email" required />
            </Modal>
        </>
    );
}
