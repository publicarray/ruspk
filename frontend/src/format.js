export const formatBoolean = (value) => ({ true: "Yes", false: "No" })[value] ?? "-";
export const formatDate = (value) => (value ? value.replace("T", " ").split(".")[0] : "-");
