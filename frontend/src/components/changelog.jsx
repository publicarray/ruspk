import DOMPurify from "dompurify";

// Changelogs come from uploaded packages and may contain simple HTML. Allow the same as spkrepo.
const ALLOWED = {
    ALLOWED_TAGS: ["a", "b", "blockquote", "br", "code", "em", "i", "li", "ol", "p", "pre", "strong", "u", "ul"],
    ALLOWED_ATTR: ["href", "title"],
    ALLOWED_URI_REGEXP: /^(https?|mailto):/i,
    ALLOW_DATA_ATTR: false,
    ALLOW_ARIA_ATTR: false,
};

export default function Changelog({ html }) {
    if (!html) return null;
    return (
        <div
            className="mb-2 [&_a]:text-blue-600 [&_a]:hover:underline dark:[&_a]:text-blue-400"
            dangerouslySetInnerHTML={{ __html: DOMPurify.sanitize(html, ALLOWED) }}
        />
    );
}
