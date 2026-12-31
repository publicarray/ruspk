import { useLayoutEffect } from "react";
import { useLocation, useNavigationType } from "react-router";

/** Start new pages at the top. Going back or forward is left to the browser, which returns to the old position. */
export default function ScrollToTop() {
    const { pathname } = useLocation();
    const type = useNavigationType();
    useLayoutEffect(() => {
        if (type !== "POP") window.scrollTo(0, 0);
        // only for another page, not for filters in the address
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [pathname]);
    return null;
}
