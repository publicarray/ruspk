import { Link } from "react-router";

export function AuthInput({ label, ...props }) {
    return (
        <label className="font-semibold text-sm block">
            {label}
            <input className="border rounded-lg px-3 py-2 mt-1 mb-5 text-sm w-full font-normal" required {...props} />
        </label>
    );
}

export const AUTH_LINK =
    "inline-block transition duration-200 mx-5 px-5 py-4 text-sm rounded-lg text-gray-500 hover:bg-gray-100";

export function AuthLink(props) {
    return <Link className={AUTH_LINK} {...props} />;
}

/** The card with a form on the login, registration and password pages. Without `onSubmit` there is no button. */
export default function AuthCard({ onSubmit, submitLabel, processing, disabled, error, message, children, footer }) {
    return (
        <main className="min-h-screen bg-gray-100 dark:bg-gray-900 flex flex-col justify-center sm:py-12">
            <div className="p-10 mx-auto md:w-full md:max-w-md">
                <div className="bg-white shadow-sm w-full rounded-lg divide-y divide-gray-200">
                    <form onSubmit={onSubmit} className="px-5 py-7 text-gray-600 relative overflow-hidden">
                        {children}
                        {error && <p className="text-red-500 font-bold pb-1">{error}</p>}
                        {message && <p className="font-bold pb-1">{message}</p>}
                        {onSubmit && (
                            <button
                                type="submit"
                                disabled={processing || disabled}
                                className="transition duration-200 bg-blue-500 hover:bg-blue-600 focus:bg-blue-700 focus:ring-4 focus:ring-blue-500/50 text-white w-full py-2.5 rounded-lg text-sm shadow-xs hover:shadow-md font-semibold text-center disabled:opacity-50"
                            >
                                {processing ? (
                                    <span className="inline-block h-5 w-5 mx-3 border-solid animate-spin rounded-full border-white border-t-transparent border-4" />
                                ) : (
                                    <>
                                        <span className="mr-2">{submitLabel}</span>
                                        <svg
                                            xmlns="http://www.w3.org/2000/svg"
                                            fill="none"
                                            viewBox="0 0 24 24"
                                            stroke="currentColor"
                                            className="w-4 h-4 inline-block"
                                        >
                                            <path
                                                strokeLinecap="round"
                                                strokeLinejoin="round"
                                                strokeWidth="2"
                                                d="M17 8l4 4m0 0l-4 4m4-4H3"
                                            />
                                        </svg>
                                    </>
                                )}
                            </button>
                        )}
                    </form>
                    {footer && <div className="py-5">{footer}</div>}
                </div>
                <Link
                    to="/"
                    className="inline-block my-5 mx-5 px-5 py-4 text-sm rounded-lg text-gray-500 dark:text-gray-400 hover:bg-gray-200 dark:hover:bg-gray-800"
                >
                    &larr; Back to the home page
                </Link>
            </div>
        </main>
    );
}
