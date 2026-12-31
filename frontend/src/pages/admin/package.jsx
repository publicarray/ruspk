import { useState } from "react";
import useSWR from "swr";
import { del, get, post, put } from "../../api";
import Button from "../../components/button";
import Checkboxes from "../../components/checkboxes";
import DataTable, { useList } from "../../components/data-table";
import DeleteBtn from "../../components/delete-btn";
import EditBtn from "../../components/edit-btn";
import Field from "../../components/field";
import Modal from "../../components/modal";
import { DetailsLink } from "../../components/details";
import Filters, { YES_NO } from "../../components/filters";
import Select from "../../components/select";
import { formatBoolean, formatCount, formatDay } from "../../format";
import { useProfile } from "../../profile";

export default function AdminPackagePage() {
    const list = useList("admin/package", "name");
    const { isAdmin } = useProfile();
    const { data: users } = useSWR("/api/username", get);
    // the package in the dialog, without an id for a new one
    const [editing, setEditing] = useState(null);

    const columns = [
        {
            header: "Name",
            sort: "name",
            cell: (row) => <DetailsLink to={list.link(`/admin/package/${row.id}`)}>{row.name}</DetailsLink>,
        },
        { header: "Author", sort: "author", cell: (row) => row.author?.username },
        { header: "Maintainers", cell: (row) => row.maintainers.map((user) => user.username).join(", ") },
        { header: "Downloads", sort: "download_count", cell: (row) => formatCount(row.download_count) },
        {
            header: "Last 90 days",
            sort: "recent_download_count",
            cell: (row) => formatCount(row.recent_download_count),
        },
        { header: "Last download", nowrap: true, sort: "last_download_date", cell: (row) => formatDay(row.last_download_date) },
        { header: "Archived", sort: "archived", cell: (row) => formatBoolean(row.archived) },
        { header: "Added", nowrap: true, sort: "insert_date", cell: (row) => formatDay(row.insert_date) },
        {
            header: "Actions",
            cell: (row) => (
                <div className="flex">
                    <EditBtn what={`package ${row.name}`} onClick={() => setEditing(row)} />
                    {isAdmin && (
                        <DeleteBtn
                            what={`package ${row.name} with all its versions, builds and files`}
                            onDelete={() => list.change(() => del(`/api/package/${row.id}`))}
                        />
                    )}
                </div>
            ),
        },
    ];

    async function save(form) {
        const people = {
            author_id: form.get("author") ? Number(form.get("author")) : null,
            maintainers: form.getAll("maintainers").map(Number),
        };
        if (editing.id) await put("/api/package", { id: editing.id, ...people });
        else await post("/api/package", { name: form.get("name"), ...people });
        list.refresh();
    }

    return (
        <>
            <h1 className="text-2xl my-4">Package</h1>
            <Filters
                list={list}
                filters={[
                    { name: "q", label: "Name" },
                    { name: "author", label: "Author" },
                    { name: "archived", label: "Archived", options: YES_NO },
                ]}
            />
            <DataTable list={list} columns={columns} />
            <Button disabled={!users} onClick={() => setEditing({})}>
                Add Package
            </Button>
            <Modal
                isOpen={editing !== null && users !== undefined}
                onClose={() => setEditing(null)}
                title={editing?.id ? `Edit ${editing.name}` : "Add Package"}
                submitLabel={editing?.id ? "Save" : "Add"}
                onSubmit={save}
            >
                {!editing?.id && <Field data-autofocus label="Name:" name="name" maxLength="50" required />}
                <Select label="Author:" name="author" defaultValue={editing?.author?.id ?? ""}>
                    <option value="">Nobody</option>
                    {users?.map((user) => (
                        <option key={user.id} value={user.id}>
                            {user.username}
                        </option>
                    ))}
                </Select>
                <Checkboxes
                    legend="Maintainers:"
                    name="maintainers"
                    options={(users ?? []).map((user) => ({ value: user.id, label: user.username }))}
                    checked={editing?.maintainers?.map((user) => user.id) ?? []}
                />
                <p className="text-sm">Maintainers with the developer role can publish new versions.</p>
            </Modal>
        </>
    );
}
