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
import Search from "../../components/search";
import { formatBoolean, formatDate } from "../../format";

export default function UserPage() {
    const list = useList("user");
    const { data: roles } = useSWR("/api/role", get);
    const [selected, setSelected] = useState(new Set());
    const [editing, setEditing] = useState(null);

    const columns = [
        { header: "Id", cell: (row) => row.id },
        { header: "Username", cell: (row) => row.username },
        { header: "E-mail", cell: (row) => row.email },
        { header: "Roles", cell: (row) => row.roles.join(", ") },
        { header: "Active", cell: (row) => formatBoolean(row.active) },
        { header: "2FA", cell: (row) => formatBoolean(row.two_factor) },
        { header: "Confirmed", cell: (row) => formatDate(row.confirmed_at) },
        {
            header: "Actions",
            cell: (row) => (
                <div className="flex">
                    <EditBtn what={`user ${row.username}`} onClick={() => setEditing(row)} />
                    <DeleteBtn
                        what={`user ${row.username}`}
                        onDelete={() => list.change(() => del(`/api/user/${row.id}`))}
                    />
                </div>
            ),
        },
    ];

    // activate, deactivate or disable_two_factor
    async function run(action) {
        await list.change(() => post(`/api/user/action/${action}`, { ids: [...selected] }));
        setSelected(new Set());
    }

    async function save(form) {
        await put("/api/user", {
            id: editing.id,
            username: form.get("username"),
            roles: form.getAll("roles"),
            active: form.has("active"),
        });
        list.refresh();
    }

    return (
        <>
            <h1 className="text-2xl my-4">Users</h1>
            <Search list={list} label="Search by name or e-mail" />
            <DataTable list={list} columns={columns} selected={selected} onSelect={setSelected} />
            <Button className="mr-4 mb-4" disabled={!selected.size} onClick={() => run("activate")}>
                Activate
            </Button>
            <Button
                color="gray"
                disabled={!selected.size}
                onClick={() => window.confirm("Deactivate the selected users?") && run("deactivate")}
            >
                Deactivate
            </Button>
            <Button
                className="ml-4"
                color="gray"
                disabled={!selected.size}
                onClick={() =>
                    window.confirm(
                        "Turn off two-factor login for the selected users? Make sure that they asked for it themselves.",
                    ) && run("disable_two_factor")
                }
            >
                Turn off 2FA
            </Button>
            <Modal
                isOpen={editing !== null}
                onClose={() => setEditing(null)}
                title="Edit User"
                submitLabel="Save"
                onSubmit={save}
            >
                <Field
                    data-autofocus
                    label="Username:"
                    name="username"
                    maxLength="50"
                    defaultValue={editing?.username}
                    required
                />
                <Checkboxes
                    legend="Roles:"
                    name="roles"
                    options={(roles ?? []).map((role) => ({ value: role.name, label: role.description || role.name }))}
                    checked={editing?.roles ?? []}
                />
                <label className="block">
                    <input type="checkbox" className="mr-2" name="active" defaultChecked={editing?.active} />
                    Active
                </label>
            </Modal>
        </>
    );
}
