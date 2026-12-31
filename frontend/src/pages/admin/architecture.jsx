import { useState } from "react";
import { post } from "../../api";
import Button from "../../components/button";
import DataTable, { useList } from "../../components/data-table";
import Field from "../../components/field";
import Modal from "../../components/modal";
import Search from "../../components/search";
import { formatCount } from "../../format";

const columns = [
    { header: "Code", sort: "code", cell: (row) => row.code },
    { header: "By NAS", sort: "nas_count", cell: (row) => formatCount(row.nas_count) },
    { header: "By NAS (90 days)", sort: "recent_nas_count", cell: (row) => formatCount(row.recent_nas_count) },
    { header: "By build", sort: "build_count", cell: (row) => formatCount(row.build_count) },
    { header: "By build (90 days)", sort: "recent_build_count", cell: (row) => formatCount(row.recent_build_count) },
];

export default function ArchitecturePage() {
    const list = useList("admin/architecture", "code");
    const [isOpen, setIsOpen] = useState(false);

    async function add(form) {
        await post("/api/architecture", { code: form.get("code") });
        list.refresh();
    }

    return (
        <>
            <h1 className="text-2xl my-4">Architecture</h1>
            <p className="mb-4">
                Downloads are counted for the architecture of the NAS and for the one its build was made for.
            </p>
            <Search list={list} label="Search" />
            <DataTable list={list} columns={columns} />
            <Button onClick={() => setIsOpen(true)}>Add Architecture</Button>
            <Modal
                isOpen={isOpen}
                onClose={() => setIsOpen(false)}
                title="Add Architecture"
                submitLabel="Add"
                onSubmit={add}
            >
                <Field data-autofocus label="Architecture:" name="code" pattern="[A-Za-z0-9_\-]+" maxLength="20" required />
            </Modal>
        </>
    );
}
