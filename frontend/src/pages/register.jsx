import { useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import useSWR from "swr";
import { get, post } from "../api";
import AuthCard, { AuthInput, AuthLink } from "../components/auth-card";

const SCRIPT = "https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit";

function loadTurnstile() {
    if (window.turnstile) return Promise.resolve(window.turnstile);
    return new Promise((resolve, reject) => {
        const script = document.createElement("script");
        script.src = SCRIPT;
        script.onload = () => resolve(window.turnstile);
        script.onerror = () => {
            script.remove();
            reject(new Error("The bot protection could not be loaded."));
        };
        document.head.append(script);
    });
}

/** Cloudflare's bot protection. Give it a new `key` for a new token, they only work once. */
function Turnstile({ siteKey, onToken, onError }) {
    const container = useRef(null);
    useEffect(() => {
        let id;
        let removed = false;
        loadTurnstile().then(
            (turnstile) => {
                if (removed) return;
                id = turnstile.render(container.current, {
                    sitekey: siteKey,
                    callback: onToken,
                    "expired-callback": () => onToken(""),
                });
            },
            (e) => onError(e.message),
        );
        return () => {
            removed = true;
            if (id !== undefined) window.turnstile.remove(id);
        };
    }, [siteKey, onToken, onError]);
    return <div ref={container} className="mb-5" />;
}

export default function RegisterPage() {
    const { data: settings, error: unavailable } = useSWR("/api/settings", get);
    const [attempt, setAttempt] = useState(0);
    const [token, setToken] = useState("");
    const [processing, setProcessing] = useState(false);
    const [error, setError] = useState("");
    const [message, setMessage] = useState("");

    async function onSubmit(event) {
        event.preventDefault();
        const form = Object.fromEntries(new FormData(event.target));
        setProcessing(true);
        setError("");
        try {
            const { username, email, password, website } = form;
            setMessage((await post("/register", { username, email, password, website, turnstile: token })).message);
        } catch (e) {
            setError(e.message);
            setToken("");
            setAttempt(attempt + 1);
        }
        setProcessing(false);
    }

    const closed = settings && !settings.registration;
    const footer = (
        <>
            <AuthLink to="/login">Login</AuthLink>
            {settings?.mail && <AuthLink to="/confirm">Resend confirmation</AuthLink>}
        </>
    );
    return (
        <>
            <title>SynoCommunity - Register</title>
            <AuthCard
                onSubmit={closed || message ? undefined : onSubmit}
                submitLabel="Register"
                processing={processing}
                disabled={!token}
                error={error || unavailable?.message}
                message={closed ? "Registration is closed on this server." : message}
                footer={footer}
            >
                {settings && !closed && !message && (
                    <>
                        <AuthInput label="Username" name="username" minLength="4" maxLength="50" autoComplete="username" />
                        <AuthInput label="E-mail" type="email" name="email" maxLength="254" autoComplete="email" />
                        <AuthInput
                            label="Password"
                            type="password"
                            name="password"
                            minLength="8"
                            autoComplete="new-password"
                        />
                        {/* only bots fill this in */}
                        <div aria-hidden="true" className="absolute -left-[9999px]">
                            <label>
                                Website
                                <input name="website" tabIndex="-1" autoComplete="off" />
                            </label>
                        </div>
                        <Turnstile
                            key={attempt}
                            siteKey={settings.turnstile_site_key}
                            onToken={setToken}
                            onError={setError}
                        />
                        <p className="text-sm mb-5">
                            Package users do not need an account. It is for{" "}
                            <Link className="underline" to="https://github.com/SynoCommunity/spksrc">
                                package developers
                            </Link>{" "}
                            and has to be activated by an administrator.
                        </p>
                    </>
                )}
            </AuthCard>
        </>
    );
}
