export default function EditBtn({ what, onClick }) {
    return (
        <button
            type="button"
            title={`Edit ${what}`}
            aria-label={`Edit ${what}`}
            onClick={onClick}
            className="w-6 mr-2 text-blue-900 dark:text-blue-400 transform hover:text-blue-500 hover:scale-125"
        >
            <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    strokeWidth="2"
                    d="M15.232 5.232l3.536 3.536m-2.036-5.036a2.5 2.5 0 113.536 3.536L6.5 21.036H3v-3.572L16.732 3.732z"
                />
            </svg>
        </button>
    );
}
