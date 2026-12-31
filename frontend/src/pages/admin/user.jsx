import DataTable, { useList } from "../../components/data-table";
import { formatBoolean, formatDate } from "../../format";

const columns = [
    { header: "Id", cell: (row) => row.id },
    { header: "Username", cell: (row) => row.username },
    { header: "E-mail", cell: (row) => row.email },
    { header: "Active", cell: (row) => formatBoolean(row.active) },
    { header: "Confirmed", cell: (row) => formatDate(row.confirmed_at) },
];

export default function UserPage() {
    const list = useList("user");
    return (
        <>
            <h1 className="text-2xl my-4">Users</h1>
            <DataTable list={list} columns={columns} />
        </>
    );
}
