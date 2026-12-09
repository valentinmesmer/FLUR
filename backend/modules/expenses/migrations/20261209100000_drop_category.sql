-- SPDX-License-Identifier: MIT
-- The optional category of an entry is gone (rule EX12 removed): drop the column and its data.
alter table m_expenses_entry drop column category;
