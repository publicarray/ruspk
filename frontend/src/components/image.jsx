import { useState } from "react";
import { fileUrl } from "../api";

/** An image of the repository: the first of `paths` that exists, or else a plain box. */
export default function Image({ paths, alt = "", className = "", ...props }) {
    const [index, setIndex] = useState(0);
    if (index >= paths.length) {
        const size = { width: +props.width, height: +props.height };
        return <span className={`${className} block shrink-0 bg-gray-300 dark:bg-gray-700`} style={size} />;
    }
    return (
        <img
            src={fileUrl(paths[index])}
            alt={alt}
            className={className}
            loading="lazy"
            onError={() => setIndex(index + 1)}
            {...props}
        />
    );
}

/** The icon of a package version. Not every package has a large one. */
export function PackageIcon({ name, revision, ...props }) {
    const paths = [256, 120, 72].map((size) => `${name}/${revision}/icon_${size}.png`);
    return <Image key={paths[0]} paths={paths} width="256" height="256" {...props} />;
}
