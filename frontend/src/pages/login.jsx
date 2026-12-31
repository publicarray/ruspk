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

    async function onSubmit(event) {
        event.preventDefault();
        const form = new FormData(event.target);
        setProcessing(true);
        setError("");
        try {
            await login(form.get("email"), form.get("password"));
            // forget what the previous user could see
            await mutate(() => true, undefined, { revalidate: false });
            navigate("/admin", { replace: true });
        } catch (e) {
            setError(e.status === 401 ? "Invalid Credentials" : e.message);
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
                    settings?.mail && (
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
                <AuthInput label="E-mail" type="email" name="email" autoComplete="username" />
                <AuthInput label="Password" type="password" name="password" autoComplete="current-password" />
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
