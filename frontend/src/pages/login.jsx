import { useState } from "react";
import { useNavigate } from "react-router";
import { login, post } from "../api";
import AuthCard, { AuthInput } from "../components/auth-card";
import Field from "../components/field";
import Modal from "../components/modal";

export default function LoginPage() {
    const navigate = useNavigate();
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
            navigate("/admin", { replace: true });
        } catch (e) {
            setError(e.status === 401 ? "Invalid Credentials" : e.message);
            setProcessing(false);
        }
    }

    async function resetPassword(form) {
        await post("/newreset", { email: form.get("email") });
        setMessage("Message sent, please check your inbox.");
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
                    <button
                        type="button"
                        onClick={() => setIsOpen(true)}
                        className="transition duration-200 mx-5 px-5 py-4 text-sm rounded-lg text-gray-500 hover:bg-gray-100"
                    >
                        Forgot Password
                    </button>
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
