const COLORS = {
    blue: "bg-blue-500 hover:bg-blue-700 dark:bg-blue-800 dark:hover:bg-blue-900",
    gray: "bg-gray-500 hover:bg-gray-700",
};

export default function Button({ className = "", color = "blue", type = "button", ...props }) {
    return (
        <button
            type={type}
            className={`${className} ${COLORS[color]} py-3 px-6 text-white rounded-lg shadow-lg block md:inline-block
                focus:outline-hidden focus:ring-2 focus:ring-blue-600/50 disabled:opacity-50`}
            {...props}
        />
    );
}
