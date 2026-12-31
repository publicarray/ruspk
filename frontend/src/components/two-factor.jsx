import { useState } from "react";
import { enableTwoFactor, post } from "../api";
import Button from "./button";
import Field from "./field";
import Modal from "./modal";

const CodeField = (props) => <Field label="Code from the app" name="code" autoComplete="one-time-code" required {...props} />;

function RecoveryCodes({ codes, onDone }) {
    return (
        <div className="my-4 max-w-lg rounded-lg border-2 border-amber-500 p-4">
            <h3 className="font-semibold">Save your recovery codes</h3>
            <p>
                Each of them works once instead of a code from the app, for example if you lose your phone. Keep them in a
                safe place, they are not shown again.
            </p>
            <pre className="my-4 grid grid-cols-1 gap-1 sm:grid-cols-2">
                {codes.map((code) => (
                    <code key={code}>{code}</code>
                ))}
            </pre>
            <Button className="mr-4 mb-2" color="gray" onClick={() => navigator.clipboard?.writeText(codes.join("\n"))}>
                Copy
            </Button>
            <Button onClick={onDone}>I saved them</Button>
        </div>
    );
}

/** Two-factor login on the profile page */
export default function TwoFactor({ username, state, refresh }) {
    const [setup, setSetup] = useState(null);
    // "disable" or "recovery_codes"
    const [dialog, setDialog] = useState("");
    const [codes, setCodes] = useState(null);
    const [error, setError] = useState("");

    async function start() {
        setError("");
        try {
            setSetup(await post("/api/profile/two_factor/setup", {}));
        } catch (e) {
            setError(e.message);
        }
    }

    async function enable(form) {
        setCodes(await enableTwoFactor(form.get("password"), setup.secret, form.get("code")));
        await refresh();
    }

    async function confirm(form) {
        const result = await post(`/api/profile/two_factor/${dialog}`, { code: form.get("code") });
        setCodes(result.recovery_codes ?? null);
        await refresh();
    }

    return (
        <section className="my-6">
            <h2 className="font-semibold text-lg">Two-Factor Login</h2>
            {state.required && !state.enabled && (
                <p className="my-2 font-bold text-red-500">Your account needs this before you can do anything else.</p>
            )}
            {state.enabled ? (
                <p>
                    On. You have {state.recovery_codes} unused recovery {state.recovery_codes === 1 ? "code" : "codes"}.
                </p>
            ) : (
                <p>Off. Protect your account with a code from an authenticator app in addition to your password.</p>
            )}
            {codes && <RecoveryCodes codes={codes} onDone={() => setCodes(null)} />}
            <div className="mt-4">
                {state.enabled ? (
                    <>
                        <Button className="mr-4 mb-2" onClick={() => setDialog("recovery_codes")}>
                            New recovery codes
                        </Button>
                        <Button color="gray" onClick={() => setDialog("disable")}>
                            Turn off
                        </Button>
                    </>
                ) : state.available ? (
                    <Button onClick={start}>Turn on</Button>
                ) : (
                    <p className="text-gray-500 dark:text-gray-400">This server is not set up for it (JWT_SECRET).</p>
                )}
            </div>
            {error && <p className="text-red-500 font-bold mt-2">{error}</p>}
            <Modal
                isOpen={setup !== null}
                onClose={() => setSetup(null)}
                title="Turn on two-factor login"
                submitLabel="Turn on"
                onSubmit={enable}
            >
                {setup && (
                    <>
                        <p>Scan this with an authenticator app such as Aegis, 2FAS or Google Authenticator:</p>
                        <img
                            className="mx-auto my-4 size-48"
                            src={`data:image/svg+xml,${encodeURIComponent(setup.qr)}`}
                            alt="QR code for the authenticator app"
                        />
                        <p>
                            On this device, <a className="text-blue-600 underline dark:text-blue-400" href={setup.uri}>open the app</a>{" "}
                            or enter this key:
                        </p>
                        <code className="mb-4 block break-all">{setup.secret.match(/.{1,4}/g).join(" ")}</code>
                        <CodeField data-autofocus inputMode="numeric" />
                        <input type="hidden" name="username" autoComplete="username" value={username} />
                        <Field label="Your password" name="password" type="password" autoComplete="current-password" required />
                    </>
                )}
            </Modal>
            <Modal
                isOpen={dialog !== ""}
                onClose={() => setDialog("")}
                title={dialog === "disable" ? "Turn off two-factor login" : "New recovery codes"}
                submitLabel={dialog === "disable" ? "Turn off" : "Replace the old codes"}
                onSubmit={confirm}
            >
                <CodeField data-autofocus label="Code from the app, or a recovery code" />
            </Modal>
        </section>
    );
}
