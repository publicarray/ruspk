/** A list of checkboxes with one name. `options`: `{ value, label }`. */
export default function Checkboxes({ legend, name, options, checked }) {
    return (
        <fieldset className="mb-2">
            <legend>{legend}</legend>
            <div className="border rounded-sm dark:border-gray-600 px-3 py-2 max-h-48 overflow-y-auto">
                {options.map(({ value, label }) => (
                    <label key={value} className="block">
                        <input
                            type="checkbox"
                            className="mr-2"
                            name={name}
                            value={value}
                            defaultChecked={checked.includes(value)}
                        />
                        {label}
                    </label>
                ))}
            </div>
        </fieldset>
    );
}
