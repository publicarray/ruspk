import { Dialog, DialogBackdrop, DialogPanel, DialogTitle } from "@headlessui/react";
import { useState } from "react";
import Button from "./button";

/** A form in a dialog. `onSubmit` gets the form data; the dialog stays open and shows the message when it throws. */
export default function Modal({ isOpen, onClose, title, submitLabel, onSubmit, children }) {
    const [error, setError] = useState("");
    const [busy, setBusy] = useState(false);

    function close() {
        setError("");
        onClose();
    }

    async function submit(event) {
        event.preventDefault();
        setBusy(true);
        setError("");
        try {
            await onSubmit(new FormData(event.target));
            close();
        } catch (e) {
            setError(e.message);
        } finally {
            setBusy(false);
        }
    }

    return (
        <Dialog open={isOpen} onClose={close} className="relative z-10">
            <DialogBackdrop transition className="fixed inset-0 bg-black/80 duration-200 ease-out data-closed:opacity-0" />
            <div className="fixed inset-0 overflow-y-auto p-10">
                <DialogPanel
                    transition
                    className="max-w-lg m-auto bg-white dark:bg-gray-900 dark:text-white rounded-3xl duration-200 ease-out data-closed:scale-95 data-closed:opacity-0"
                >
                    <form onSubmit={submit}>
                        <DialogTitle className="p-6 mb-4 text-xl font-medium leading-6 text-white bg-gray-700 rounded-t-2xl">
                            {title}
                        </DialogTitle>
                        <div className="px-6 mb-2 text-gray-700 dark:text-gray-200">
                            {children}
                            {error && <p className="text-red-500 font-bold">{error}</p>}
                        </div>
                        <div className="p-6 mt-4 bg-gray-100 dark:bg-gray-800 flex justify-end rounded-b-2xl">
                            <Button color="gray" className="mr-4" onClick={close}>
                                Cancel
                            </Button>
                            <Button type="submit" disabled={busy}>
                                {submitLabel}
                            </Button>
                        </div>
                    </form>
                </DialogPanel>
            </div>
        </Dialog>
    );
}
