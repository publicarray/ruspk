export default function Select({ label, children, ...props }) {
    return (
        <label className="block mb-2">
            {label}
            <select
                className="shadow-sm border rounded-sm w-full py-2 px-3 text-gray-700 dark:bg-gray-800 dark:border-gray-600 dark:text-gray-200 leading-tight"
                {...props}
            >
                {children}
            </select>
        </label>
    );
}
